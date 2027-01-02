//! Tests of the graph and the sizes. Each expected number is worked out by hand from notation 2.3, 3.1 and 3.2, and the
//! decisions of step 2 of M0v; none comes from the output of the code. A cell is 1233/2048 of the size: at 12,
//! `n` cells are `n × 1233 × 1200 / 2048` hundredths, rounded to the nearest (7.22 units for one).

mod arms;
mod back;
mod branches;
mod constants;
mod crossings;
mod discs;
mod entries;
mod fields;
mod function_edge;
mod function_slides;
mod holes;
mod leftward;
mod notches;
mod open;
mod outputs;
mod panel;
mod preview;
mod primitives;
mod reframing;
mod routes;
mod surrounding;
mod units;
mod unknown;
mod written;

use std::borrow::Cow;
use std::collections::BTreeMap;

use labcraft_check::{Checked, Content, Found, Libraries, LibrarySource, Origin, SourceFile, check};
use labcraft_types::{Code, Interner, Limits, TypeTable};

use crate::graph::{Base, Builder, Family, Graph, Kind, Terminal, function_of, orders_of};
use crate::shape::Token;
use crate::size::{Sizer, lines};
use crate::{DiagramLimits, Drawn, Shape, ViewState, draw, svg};

struct Nothing;

impl Libraries for Nothing {
    fn find(&self, _: &str, _: Origin) -> Found {
        Found::NotFound
    }
}

fn source(shown: &str, text: &str) -> SourceFile {
    SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) }
}

/// The files as one folder; a path `dev/open.lcf` puts a file in the sub-library `dev`.
fn checked(files: &[(&str, &str)]) -> (Checked, Interner) {
    let mut names = Interner::new();
    let checked = checked_with(files, &mut names);
    (checked, names)
}

fn checked_with(files: &[(&str, &str)], names: &mut Interner) -> Checked {
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    for (path, text) in files {
        match path.rsplit_once('/') {
            Some((library, file)) => {
                let index = match root.sub_libraries.iter().position(|sub| sub.name == library) {
                    Some(index) => index,
                    None => {
                        root.sub_libraries.push(LibrarySource::new(library.to_owned(), library.to_owned(), Origin::Project));
                        root.sub_libraries.len() - 1
                    }
                };
                root.sub_libraries[index].files.push(source(file, text));
            }
            None => root.files.push(source(path, text)),
        }
    }
    check(root, &Nothing, names, &Limits::default())
}

fn index_of(checked: &Checked, shown: &str) -> usize {
    checked.files.iter().position(|file| file.shown == shown).unwrap()
}

fn graph<'a>(checked: &'a Checked, names: &'a Interner, shown: &str) -> Graph<'a> {
    graph_appearing(checked, names, shown, &crate::Appearance::default())
}

/// [`graph`], with the blocks painted as the settings of the reader ask (commands.md 9.7).
fn graph_appearing<'a>(checked: &'a Checked, names: &'a Interner, shown: &str, appearance: &crate::Appearance) -> Graph<'a> {
    let file = &checked.files[index_of(checked, shown)];
    let function = function_of(file).unwrap();
    Builder::new(checked, file, names).appearing(appearance).graph(function, &orders_of(file, function, names), u64::MAX).unwrap()
}

const SESSION: &str = "labcraft 1\n\ntype session = opaque\n";

const OPEN: &str = "labcraft 1

extern rust(crate: \"labcraft-dev\", function: \"open\")
fn open(resource: string, timeout: duration = 2 s, err: error = none) -> (session: session, err: error)
";

const QUERY: &str = "labcraft 1

extern rust(crate: \"labcraft-dev\", function: \"query_f64\")
fn query_f64(session: session, command: string, err: error = none) -> (value: f64, session: session, err: error)
";

const CLOSE: &str = "labcraft 1

extern rust(crate: \"labcraft-dev\", function: \"close\")
fn close(session: session, err: error = none) -> (err: error)
";

const MAIN: &str = "labcraft 1

use core
use dev

fn main(resource: string, err: error = none) -> (value: f64, err: error) {
    dmm, e1 = dev.open(resource, err: err)
    raw, dmm2, e2 = dev.query_f64(dmm, \"MEAS:VOLT:DC?\", err: e1)
    #close: e3 = dev.close(dmm2, err: e2)
    value = core.add(raw, 1.5)
    err = e3
}
";

const BENCH: [(&str, &str); 5] =
    [("main.lcf", MAIN), ("dev/session.lct", SESSION), ("dev/open.lcf", OPEN), ("dev/query_f64.lcf", QUERY), ("dev/close.lcf", CLOSE)];

fn bench() -> (Checked, Interner) {
    checked(&BENCH)
}

fn terminal(name: &str, ty: labcraft_types::TyId, base: Base) -> Terminal {
    Terminal {
        name: name.to_owned(),
        ty,
        family: Family { base, dimensions: 0 },
        unit: None,
        constant: None,
        ignored: false,
        reads: Vec::new(),
        ty_text: String::new(),
        place: None,
        expects: crate::graph::Expects::Type,
        seldom: None,
    }
}

/// Notation 3.1: `visa.open` has `resource` and `dmm`, then `timeout` alone, then the pair `err`, `e1`; `scpi.query_f64`
/// has `value` alone, the pair `session`, `command` alone, the pair `err`: four lines.
#[test]
fn the_lines_of_a_node_follow_notation_3_1() {
    let mut types = TypeTable::new(64);
    let text = types.intern(labcraft_types::Ty::String).unwrap();
    let error = types.intern(labcraft_types::Ty::ErrorValue).unwrap();
    let number = types.intern(labcraft_types::Ty::Duration).unwrap();
    let session = types.intern(labcraft_types::Ty::Queue(number)).unwrap();
    let open_in = [terminal("resource", text, Base::Text), terminal("timeout", number, Base::Number), terminal("err", error, Base::Error)];
    let open_out = [terminal("session", session, Base::Session), terminal("err", error, Base::Error)];
    assert_eq!(lines(&open_in, &open_out), [(Some(0), Some(0)), (Some(1), None), (Some(2), Some(1))]);
    let query_in = [terminal("session", session, Base::Session), terminal("command", text, Base::Text), terminal("err", error, Base::Error)];
    let query_out = [terminal("value", number, Base::Number), terminal("session", session, Base::Session), terminal("err", error, Base::Error)];
    assert_eq!(lines(&query_in, &query_out), [(None, Some(0)), (Some(0), Some(1)), (Some(1), None), (Some(2), Some(2))]);
    // `err` first in the signature still goes to the bottom line.
    let first_in = [terminal("err", error, Base::Error), terminal("x", number, Base::Number)];
    let first_out = [terminal("err", error, Base::Error), terminal("y", number, Base::Number)];
    assert_eq!(lines(&first_in, &first_out), [(Some(1), Some(1)), (Some(0), Some(0))]);
    // An error output with no error input is alone on the bottom line (`errors.merge`).
    let merge_in = [terminal("a", number, Base::Number), terminal("b", number, Base::Number)];
    let merge_out = [terminal("err", error, Base::Error)];
    assert_eq!(lines(&merge_in, &merge_out), [(Some(0), None), (Some(1), None), (None, Some(0))]);
    // Two sessions given back in the other order: the second pair would cross the first and is not kept; output `b`,
    // before the pair in its list, takes a line above it, input `b` one below.
    let swap_in = [terminal("a", session, Base::Session), terminal("b", session, Base::Session)];
    let swap_out = [terminal("b", session, Base::Session), terminal("a", session, Base::Session)];
    assert_eq!(lines(&swap_in, &swap_out), [(None, Some(0)), (Some(0), Some(1)), (Some(1), None)]);
}

/// The graph: nodes in canonical order, a new name for a wire draws nothing, the name of each node as cli.md 4.3 gives
/// it, the library in the band, `always` from the manifest only (none here), constants on their terminals.
#[test]
fn the_graph_has_a_node_per_drawn_line() {
    let (checked, names) = bench();
    let graph = graph(&checked, &names, "main.lcf");
    assert_eq!(graph.function, "main");
    assert_eq!(graph.bodies.len(), 1);
    let keys: Vec<&str> = graph.bodies[0].nodes.iter().map(|&index| graph.nodes[index].key.as_str()).collect();
    // Canonical order (spec 5.2): by dependencies, ties by name: `dmm`, `raw`, then `e3` (`#close`) before `value`.
    assert_eq!(keys, ["dmm", "raw", "e3", "value"]);
    let close = &graph.nodes[graph.bodies[0].nodes[2]];
    assert_eq!(close.label.as_deref(), Some("#close"));
    assert!(matches!(&close.kind, Kind::Call { qualified, short, library: Some(library), glyph: None, .. }
        if qualified == "dev.close" && short == "close" && library == "dev"));
    let raw = &graph.nodes[graph.bodies[0].nodes[1]];
    let inputs: Vec<(&str, Option<&str>)> =
        raw.inputs.iter().map(|input| (input.name.as_str(), input.constant.as_ref().map(|constant| constant.text.as_str()))).collect();
    assert_eq!(inputs, [("session", None), ("command", Some("\"MEAS:VOLT:DC?\"")), ("err", None)]);
    assert_eq!(raw.outputs.iter().map(|output| output.family.base).collect::<Vec<_>>(), [Base::Number, Base::Session, Base::Error]);
    let dmm = &graph.nodes[graph.bodies[0].nodes[0]];
    // `timeout` has a default and no argument: still a terminal, at its place, so that the node has the size of its
    // signature at every call (notation 3.2).
    let names: Vec<(&str, Option<&str>)> =
        dmm.inputs.iter().map(|input| (input.name.as_str(), input.constant.as_ref().map(|constant| constant.text.as_str()))).collect();
    assert_eq!(names, [("resource", None), ("timeout", None), ("err", None)]);
    let value = &graph.nodes[graph.bodies[0].nodes[3]];
    assert!(matches!(&value.kind, Kind::Call { glyph: Some(crate::graph::Glyph::Sign("+")), library: None, .. }));
}

/// The texts of a node in `node.title`: its name, its glyph.
fn titles(sized: &crate::size::Sized) -> Vec<String> {
    sized
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { runs, .. } if runs.iter().all(|run| run.token == "node.title") => Some(runs.iter().map(|run| run.text.as_str()).collect()),
            _ => None,
        })
        .collect()
}

/// Notation 3.2: a compact block is `node.square` wide, whatever its name or its band, and as tall as its lines need,
/// 40 at least; `query_f64` on two lines.
#[test]
fn a_compact_block_has_the_width_of_the_square() {
    let (checked, names) = bench();
    let graph = graph(&checked, &names, "main.lcf");
    let sizer = Sizer::new(false);
    let band = labcraft_types::text::ShownText::plain("dev");
    let size_of = |key: &str| {
        let node = graph.nodes.iter().find(|node| node.key == key).unwrap();
        sizer.size(node, Some(&band), None)
    };
    // `open`: three lines (`resource`, `timeout` at its place, `err`), 8 + 2 × 8 + 8 = 32, under 40.
    let open = size_of("dmm");
    assert_eq!((open.width, open.height), (4000, 4000));
    // `close`: 5 cells at 10 (5 × 1233 × 10 / 2048 = 30.10) hold in 40 less a terminal, 32: nothing grows.
    assert_eq!(size_of("e3").width, 4000);
    // `query_f64`: four lines, 8 + 3 × 8 + 8 = 40; 9 cells do not hold in 5, `query` / `f64` do.
    let raw = size_of("raw");
    assert_eq!((raw.width, raw.height), (4000, 4000));
    assert_eq!(titles(&raw), ["query", "f64"]);
    // The band of `dev`: 12 high, inside the block, at its top: nothing above it.
    assert_eq!(raw.above, 0);
    let band = raw.shapes.iter().find(|shape| matches!(shape, Shape::Rect { paint, .. } if paint.fill_token() == Some("band.fill"))).unwrap();
    assert!(matches!(band, Shape::Rect { x: 0, y: 0, width: 4000, height: 1200, .. }), "{band:?}");
    // The two lines of the name in the middle of what the band leaves, 12 to 40: around 26.
    let middles: Vec<i64> = raw
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { y, runs, .. } if runs.iter().any(|run| run.token == "node.title") => Some(*y),
            _ => None,
        })
        .collect();
    assert_eq!(middles.len(), 2);
    assert!(middles[0] < 2600 && middles[1] > 2600 && middles[0] > 1200, "{middles:?}");
    // A band wider than the block, which `bands` would have cut, widens nothing.
    let wide = labcraft_types::text::ShownText::plain("dmm_driver");
    let node = graph.nodes.iter().find(|node| node.key == "dmm").unwrap();
    assert_eq!(sizer.size(node, Some(&wide), None).width, 4000);
}

/// Notation 3.2: a name on one line when it holds; else cut at an underscore when both parts hold, where the longer line
/// is shortest; else the first line as far as the last underscore that it holds; else the first word, cut, and the rest;
/// else, a single word of two lines at most, two halves, the first the longer; else as far as it holds, the rest cut by
/// `…`.
#[test]
fn a_name_holds_on_two_lines_of_the_block() {
    // 40 less a terminal of 6: 34. At 9 a cell is 1233 × 9 / 2048 = 5.42: 6 cells are 32.51, 7 are 37.93.
    assert_eq!(crate::size::name_cells(), 6);
    let cut_of = |name: &str| -> Vec<String> {
        let source = format!("labcraft 1\n\nfn main(x: f64) -> (y: f64) {{\n    y = {name}(x)\n}}\n");
        let callee = format!("labcraft 1\n\nfn {name}(x: f64) -> (y: f64) {{\n    y = x\n}}\n");
        let (checked, names) = checked(&[("main.lcf", &source), (&format!("{name}.lcf"), &callee)]);
        let graph = graph(&checked, &names, "main.lcf");
        titles(&Sizer::new(false).size(&graph.nodes[0], None, None))
    };
    assert_eq!(cut_of("open"), ["open"]);
    assert_eq!(cut_of("a_b"), ["a_b"]);
    // Both parts hold: `query` (5) and `f64` (3).
    assert_eq!(cut_of("query_f64"), ["query", "f64"]);
    // No part pair holds: the first line takes `bench`, the underscore after it is the cut, `selftest` is cut to 5 and `…`.
    assert_eq!(cut_of("bench_selftest"), ["bench", "selft\u{2026}"]);
    // `read_` holds, `read_dc_` does not: cut at the first underscore.
    assert_eq!(cut_of("read_dc_volts"), ["read", "dc_vo\u{2026}"]);
    assert_eq!(cut_of("count_to_fixed"), ["count", "to_fi\u{2026}"]);
    // A single word of two lines at most: two halves, the first the longer: 7 cells give 4 and 3, 6 give 3 and 3.
    assert_eq!(cut_of("elapsed"), ["elap", "sed"]);
    assert_eq!(cut_of("measure"), ["meas", "ure"]);
    // 6 cells hold on one line.
    assert_eq!(cut_of("settle"), ["settle"]);
    // Both parts hold: `append` (6) and `csv` (3).
    assert_eq!(cut_of("append_csv"), ["append", "csv"]);
    // The first word does not hold (`average`, 7) and no underscore is in what holds: each part on its line, `average`
    // cut to 5 and `…`.
    assert_eq!(cut_of("average_csv"), ["avera\u{2026}", "csv"]);
    // A grapheme of 2 cells: `ab一cde` is 1 + 1 + 2 + 1 + 1 + 1 = 7 cells; the shortest first line of 4 or more is `ab一`.
    assert_eq!(cut_of("ab\u{4E00}cde"), ["ab\u{4E00}", "cde"]);
    // More than two lines: 13 cells, as far as the first line holds, the rest cut.
    assert_eq!(cut_of("abcdefghijklm"), ["abcdef", "ghijk\u{2026}"]);
    // An underscore that would leave a line empty is no cut: a single word of 9 cells, halves of 5 and 4.
    assert_eq!(cut_of("abcdefgh_"), ["abcde", "fgh_"]);
    assert_eq!(cut_of("abcd_e_"), ["abcd", "e_"]);
    // Two cuts whose longer line is 5: the first.
    assert_eq!(cut_of("ab_cd_ef"), ["ab", "cd_ef"]);
}

/// Notation 3.1, 3.2: an optional input of a primitive left to its default has the family of its table, so that an `err`
/// keeps the bottom line whatever the call wires; a variadic primitive given no value has no input.
#[test]
fn a_primitive_has_its_size_whatever_a_call_wires() {
    let source = "labcraft 1\n\nuse errors\nuse time\n\nfn main(e: error) -> (a: error, b: error, c: error) {\n    a = time.wait(1 s)\n    b = time.wait(1 s, err: e)\n    c = errors.merge()\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let graph = graph(&checked, &names, "main.lcf");
    let sizer = Sizer::new(false);
    let of = |key: &str| graph.nodes.iter().find(|node| node.key == key).unwrap();
    for key in ["a", "b"] {
        assert_eq!(of(key).inputs.iter().map(|input| input.family.base).collect::<Vec<_>>(), [Base::Number, Base::Error], "{key}");
        let sized = sizer.size(of(key), None, None);
        // Two lines, `duration` alone on the first place, 8 below the top, then the `err` pair on the last one, 8 above
        // the bottom of 40, at 32.
        assert_eq!((sized.inputs.clone(), sized.outputs.clone()), (vec![(0, 800), (0, 3200)], vec![(4000, 3200)]), "{key}");
    }
    assert!(of("c").inputs.is_empty());
}

/// Notation 3.2: lines from the top, 8 below the upper edge and `node.pitch` apart, whatever they carry; past four
/// lines, the block grows down by two places, never across.
#[test]
fn a_block_grows_by_its_lines_only() {
    let size_of = |count: usize| {
        let params: Vec<String> = (0..count).map(|index| format!("p{index}: f64")).collect();
        let callee = format!("labcraft 1\n\nfn many({}) -> (y: f64) {{\n    y = p0\n}}\n", params.join(", "));
        let source = format!("labcraft 1\n\nfn main(x: f64) -> (y: f64) {{\n    y = many({})\n}}\n", vec!["x"; count].join(", "));
        let (checked, names) = checked(&[("main.lcf", &source), ("many.lcf", &callee)]);
        let graph = graph(&checked, &names, "main.lcf");
        Sizer::new(false).size(&graph.nodes[0], None, None)
    };
    let four = size_of(4);
    // Four lines 8 apart need 8 + 24 + 8 = 40: the square.
    assert_eq!((four.width, four.height), (4000, 4000));
    let inputs: Vec<(i64, i64)> = four
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Circle { x: 0, y, radius, .. } => Some((*y, *radius)),
            _ => None,
        })
        .collect();
    // From the top: 8, then 16, 24, 32; a terminal of 6 has a radius of 3.
    assert_eq!(inputs, [(800, 300), (1600, 300), (2400, 300), (3200, 300)]);
    // Five lines do not hold in four places: two more, 40 + 16 = 56.
    let five = size_of(5);
    assert_eq!((five.width, five.height), (4000, 5600));
}

/// Notation 3.2: five lines do not hold in four places: the block grows by two places, to 56, every input on the left,
/// an optional one too, and the `err` pair on the last place, 8 above the bottom. `after:` changes nothing of it.
#[test]
fn a_block_of_five_lines_grows_by_two_places() {
    let callee =
        "labcraft 1\n\nfn wide(a: f64, b: f64, c: f64, d: f64 = 1.0, err: error = none) -> (y: f64, err: error) {\n    y = a\n    err = err\n}\n";
    let plain = "labcraft 1\n\nfn main(x: f64, e: error) -> (y: f64, err: error) {\n    y, err = wide(x, x, x, 2.0, err: e)\n}\n";
    let ordered = "labcraft 1\n\nfn main(x: f64, z: f64, e: error) -> (y: f64, err: error) {\n    y, err = wide(x, x, x, 2.0, after: z, err: e)\n}\n";
    for source in [plain, ordered] {
        let (checked, names) = checked(&[("main.lcf", source), ("wide.lcf", callee)]);
        assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
        let graph = graph(&checked, &names, "main.lcf");
        let sized = Sizer::new(false).size(&graph.nodes[0], None, None);
        // 8, 16, 24, 32 for `a` (with `y`), `b`, `c`, `d`; 56 - 8 = 48 for the `err` pair.
        assert_eq!((sized.width, sized.height), (4000, 5600));
        assert_eq!(sized.inputs, [(0, 800), (0, 1600), (0, 2400), (0, 3200), (0, 4800)]);
        assert_eq!(sized.outputs, [(4000, 800), (4000, 4800)]);
    }
}

/// Notation 3.2 (#419): a variadic call or an array has one place per value, none empty, one at least, and grows by one
/// place at a time; its values take the places from the top, the last error one too (spec 11.2: a value of a variadic
/// parameter is never the `err` pair). Heights worked out by hand: 8 above the first place, 8 between two, 8 below.
#[test]
fn a_variadic_call_or_an_array_is_as_tall_as_its_values() {
    let merge = |args: &str| {
        let source = format!("labcraft 1\n\nuse errors\n\nfn main(e: error) -> (err: error) {{\n    err = errors.merge({args})\n}}\n");
        let (checked, names) = checked(&[("main.lcf", &source)]);
        let graph = graph(&checked, &names, "main.lcf");
        Sizer::new(false).size(&graph.nodes[0], None, None)
    };
    // No value: one place, for its output, 16 high.
    assert_eq!(merge("").height, 1600);
    assert_eq!(merge("e").height, 1600);
    let two = merge("e, e");
    assert_eq!((two.width, two.height), (4000, 2400));
    assert_eq!(two.inputs, [(0, 800), (0, 1600)]);
    // Three values on places 1, 2, 3, not 1, 2, 4; the output beside the first.
    let three = merge("e, e, e");
    assert_eq!(three.height, 3200);
    assert_eq!(three.inputs, [(0, 800), (0, 1600), (0, 2400)]);
    assert_eq!(three.outputs, [(4000, 800)]);
    // Five: 8 + 32 + 8 = 48, one place more than four, not two.
    let five = merge("e, e, e, e, e");
    assert_eq!(five.height, 4800);
    assert_eq!(five.inputs, [(0, 800), (0, 1600), (0, 2400), (0, 3200), (0, 4000)]);
    // An array of wires: the same rule.
    let source = "labcraft 1\n\nfn main(x: f64) -> (y: [f64]) {\n    y = [x, x]\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let graph = graph(&checked, &names, "main.lcf");
    let array = Sizer::new(false).size(&graph.nodes[0], None, None);
    assert_eq!(array.height, 2400);
    assert_eq!(array.inputs, [(0, 800), (0, 1600)]);
    // A variadic parameter named `err` is no `err` pair either: its values stay in order from the top.
    let main = "labcraft 1\n\nfn main(a: error, b: error) -> (e: error) {\n    e = gather(a, b, a)\n}\n";
    let gather = "labcraft 1\n\nuse errors\n\nfn gather(err: error...) -> (e: error) {\n    e = errors.merge()\n}\n";
    let (two, names) = crate::tests::checked(&[("main.lcf", main), ("gather.lcf", gather)]);
    let drawn = crate::tests::graph(&two, &names, "main.lcf");
    let gather = Sizer::new(false).size(&drawn.nodes[0], None, None);
    assert_eq!(gather.inputs, [(0, 800), (0, 1600), (0, 2400)]);
}

/// Notation 3.2: a construction, an oblong, takes the places of a square: its five fields from the top, 8 apart, then
/// two places more, 56 high.
#[test]
fn an_oblong_takes_the_places_of_a_square() {
    let ty = "labcraft 1\n\ntype Five = struct { a: f64, b: f64, c: f64, d: f64, e: f64 }\n";
    let source = "labcraft 1\n\nfn main(x: f64) -> (y: Five) {\n    y = Five { a: x, b: x, c: x, d: x, e: x }\n}\n";
    let (checked, names) = checked(&[("main.lcf", source), ("Five.lct", ty)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let sized = Sizer::new(false).size(&graph.nodes[0], None, None);
    assert_eq!(sized.height, 5600);
    assert_eq!(sized.inputs, [(0, 800), (0, 1600), (0, 2400), (0, 3200), (0, 4000)]);
}

/// Notation 2.7, 3.2: two constants less than a box apart step outward, the lower one past the upper one, 8 from it; one 16
/// below the first keeps its place. Each has a line to its terminal, which passes between the boxes above and below it.
#[test]
fn neighbouring_pills_step_outward() {
    let callee = "labcraft 1\n\nfn three(a: f64, b: f64, c: f64) -> (y: f64) {\n    y = a\n}\n";
    let source = "labcraft 1\n\nfn main() -> (y: f64) {\n    y = three(1.0, 2.0, 3.0)\n}\n";
    let (checked, names) = checked(&[("main.lcf", source), ("three.lcf", callee)]);
    let graph = graph(&checked, &names, "main.lcf");
    let sized = Sizer::new(false).size(&graph.nodes[0], None, None);
    // Lines at 8, 16 and 24. A number of 3 cells at 10, 3 × 1233 × 10 / 2048 = 18.06, 6 in its round end and 4 on its
    // right: 28.06. Its right end 8 left of the half terminal of 6: -11; it starts at -39.06. The second, 8 lower, under 12,
    // ends 8 left of that, -47.06, and starts at -75.12. The third is 8 below the second, whose right end is 8 left of its
    // own start: it keeps its place.
    assert_eq!(sized.left, 7512);
    let boxes = [(-3906, 200, 2806, 1200), (-7512, 1000, 2806, 1200), (-3906, 1800, 2806, 1200)];
    assert_eq!(sized.constants, boxes.map(Some));
    let leads: Vec<&Vec<(i64, i64)>> = sized
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Poly { points, closed: false, .. } => Some(points),
            _ => None,
        })
        .collect();
    assert_eq!(leads, [&vec![(-1100, 800), (-300, 800)], &vec![(-4706, 1600), (-300, 1600)], &vec![(-1100, 2400), (-300, 2400)]]);
}

/// The points where the arcs of a D of `w` × `h`, 32 high or more, meet its edges (spec 11.4), worked out by hand:
/// a corner of 90° rounded by 2 meets its edges 2 from it; one of 135°, 2 / tan 67.5° = 0.83 from it, 0.59 across
/// and along on the cut.
fn d_tangents(w: i64, h: i64, primitive: bool) -> Vec<(i64, i64)> {
    // From 32 high, three places, the body of `template primitive` leaves 4 of the box above and below (spec 11.4): the
    // same D, moved.
    let inset = if primitive && h >= 3200 { 400 } else { 0 };
    let (top, bottom) = (inset, h - inset);
    vec![
        (0, top + 200),
        (200, top),
        (w - 883, top),
        (w - 741, top + 59),
        (w - 59, top + 741),
        (w, top + 883),
        (w, bottom - 883),
        (w - 59, bottom - 741),
        (w - 741, bottom - 59),
        (w - 883, bottom),
        (200, bottom),
        (0, bottom - 200),
    ]
}

/// Notation 3.2: a primitive is a D of 16 × 32 with two values in, 16 × 16 with one, its right corners cut by 8 and its
/// six corners rounded by 2, its body 4 inside the box above and below from 32 high; one input at the middle, two on the first and last places, three on the first, the middle
/// and the last, all on the left edge and on the grid; `select` with two constants keeps its size, and its neighbouring
/// pills step outward as on a block.
#[test]
fn a_primitive_is_a_d() {
    let source = "labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64, ok: bool) -> (y: f64, z: f64, w: f64) {\n    y = core.add(a, b)\n    z = core.select(ok, 1.0, 0.0)\n    w = core.neg(a)\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let graph = graph(&checked, &names, "main.lcf");
    let sizer = Sizer::new(false);
    let node = |key: &str| graph.nodes.iter().find(|node| node.key == key).unwrap();
    let add = sizer.size(node("y"), None, None);
    assert_eq!((add.width, add.height), (1600, 3200));
    assert_eq!(add.inputs, [(0, 800), (0, 2400)]);
    assert_eq!(add.outputs, [(1600, 1600)]);
    // The D of `template primitive`, from the file of `core.add` in `libs/core` (spec A.1, 11.4).
    let outline = add.shapes.iter().find_map(|shape| match shape {
        Shape::Outline { outline, .. } => sizer.outlines_drawn.borrow().get(*outline).cloned(),
        _ => None,
    });
    let outline = outline.unwrap();
    for point in d_tangents(1600, 3200, true) {
        assert!(outline.contains(&point), "{point:?}: {outline:?}");
    }
    let select = sizer.size(node("z"), None, None);
    assert_eq!((select.width, select.height), (1600, 3200));
    assert_eq!(select.inputs, [(0, 800), (0, 1600), (0, 2400)]);
    // `1.0` at 16, 3 cells at 10, 6 on its left and 4 on its right (2.7), 28.06, its right end 8 left of the half terminal:
    // from -39.06. `0.0`, 8 lower, steps past it: its right end 8 left of -39.06, from -75.12.
    assert_eq!(select.constants, [None, Some((-3906, 1000, 2806, 1200)), Some((-7512, 1800, 2806, 1200))]);
    // 16 high, one tip at (16, 8), a corner of 90° rounded by 2: its arc 2 / sin 45° - 2 = 0.83 inside the box.
    let neg = sizer.size(node("w"), None, None);
    assert_eq!((neg.width, neg.height), (1600, 1600));
    assert_eq!((neg.inputs.clone(), neg.outputs.clone()), (vec![(0, 800)], vec![(1517, 800)]));
}

/// Notation 3.2: a unit that does not hold in a D of 24 makes it wider, with 3 on each side, up to the grid; its
/// output stays on the right edge.
#[test]
fn a_long_unit_widens_the_d() {
    let source = "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (y: f64[kg/(m*s)]) {\n    y = core.with_unit(a, [kg/(m*s)])\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let graph = graph(&checked, &names, "main.lcf");
    let sized = Sizer::new(false).size(&graph.nodes[0], None, None);
    // `→kg/(m*s)`, 9 cells at 10: 9 × 1233 × 10 / 2048 = 54.19, and 3 on each side, 60.19: 64 on the grid.
    // One value in: 16 high, the output on the tip, 0.83 inside the box.
    assert_eq!((sized.width, sized.height), (6400, 1600));
    assert_eq!(sized.outputs, [(6317, 800)]);
}

/// Notation 3.2, spec 11.2: only the unit of `with_unit` and `unitless` widens the D. `→V`, 2 cells at 10, 12.04, and 3
/// on each side, 18.04, holds in the 24 of its section (`top 2`); `→mV` and `mV→`, 3 cells, 24.06: 32. `|x|`, as wide,
/// leaves `abs` at the 16 of its section (`top 1`).
#[test]
fn a_unit_widens_the_d_and_a_sign_never_does() {
    let source = "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (y: f64[V], m: f64[mV], u: f64, z: f64) {\n    y = core.with_unit(a, [V])\n    m = core.with_unit(a, [mV])\n    u = core.unitless(m, [mV])\n    z = core.abs(a)\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let graph = graph(&checked, &names, "main.lcf");
    let sizer = Sizer::new(false);
    let size = |key: &str| {
        let sized = sizer.size(graph.nodes.iter().find(|node| node.key == key).unwrap(), None, None);
        (sized.width, sized.height)
    };
    assert_eq!((size("y"), size("z")), ((2400, 1600), (1600, 1600)));
    assert_eq!((size("m"), size("u")), ((3200, 1600), (3200, 1600)));
}

/// Notation 3.2: the arrow says whether the value goes into the unit, `→V`, or comes out of it, `V→`; the unit has no
/// brackets, and no line strikes it through.
#[test]
fn the_arrow_of_a_unit_says_its_direction() {
    let source =
        "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (y: f64[V], u: f64) {\n    y = core.with_unit(a, [V])\n    u = core.unitless(y, [V])\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let graph = graph(&checked, &names, "main.lcf");
    let sizer = Sizer::new(false);
    let drawn = |key: &str| -> (Vec<String>, usize) {
        let sized = sizer.size(graph.nodes.iter().find(|node| node.key == key).unwrap(), None, None);
        let texts = sized.shapes.iter().filter_map(|shape| match shape {
            Shape::Text { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect()),
            _ => None,
        });
        (texts.collect(), sized.shapes.iter().filter(|shape| matches!(shape, Shape::Poly { closed: false, .. })).count())
    };
    assert_eq!(drawn("y"), (vec!["\u{2192}V".to_owned()], 0));
    assert_eq!(drawn("u"), (vec!["V\u{2192}".to_owned()], 0));
}

/// Notation 2.7 (#378): the glyph of a `core.with_unit` and of a `core.unitless` opens the list of the units, with a unit
/// or without one (`LC2101`); no other node has it, `core.abs` with its sign neither. Written by hand from the text.
#[test]
fn a_with_unit_and_a_unitless_say_that_their_glyph_takes_a_unit() {
    let source = "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (y: f64[V], u: f64, z: f64, w: f64) {\n    y = core.with_unit(a, [V])\n    u = core.unitless(y, [V])\n    z = core.abs(a)\n    w = core.with_unit(a)\n}\n";
    let drawing = drawing_that_says(&[("main.lcf", source)], &["LC2101", "LC3001"]);
    let glyph = |name: &str| drawing.placed.iter().find(|placed| placed.name == name).map(|placed| placed.unit_glyph);
    assert_eq!([glyph("y"), glyph("u"), glyph("z"), glyph("w")], [Some(true), Some(true), Some(false), Some(true)]);
    // Whether the call gives its unit: the list does not open on a `core.unitless` inserted from a wire that gave it one
    // (#833, notation 2.7).
    let written = |name: &str| drawing.placed.iter().find(|placed| placed.name == name).map(|placed| placed.unit_written);
    assert_eq!([written("y"), written("u"), written("z"), written("w")], [Some(true), Some(true), Some(false), Some(false)]);
}

/// Decided at step 2 of M0v: 24 for the header, the first line at 40, lines 24 apart, the last 16 above the bottom, 12
/// on each side, 24 between the names, 112 at least.
#[test]
fn a_standard_block_has_the_numbers_of_step_2() {
    let (checked, names) = bench();
    let graph = graph(&checked, &names, "main.lcf");
    let sizer = Sizer::new(true);
    let raw = graph.nodes.iter().find(|node| node.key == "raw").unwrap();
    let sized = sizer.size(raw, None, None);
    // Four lines: 40 + 3 × 24 + 16 = 128.
    assert_eq!(sized.height, 12_800);
    // At 10 a cell is 1233 × 10 / 2048. The widest line is `command`, alone, with its text: 12, then 7 cells (4214), 8,
    // the box of a text cut at 12 cells (7225), its bar of 3.5 and 4 on each side of the text (2.7), then 12: 15,789.
    // `session` and `session`: 12 + 4214 + 24 + 4214 + 12 = 13,228. The header `dev.query_f64`, 13 cells (7827), with 12 on
    // each side: 10,227. So 15,789, up to 16,000.
    assert_eq!(sized.width, 16_000);
    let close = graph.nodes.iter().find(|node| node.key == "e3").unwrap();
    // Two lines (`session` alone, then the `err` pair): 40 + 24 + 16 = 80; at least 112 wide.
    assert_eq!((sizer.size(close, None, None).height, sizer.size(close, None, None).width), (8000, 11_200));
}

/// Decided at step 2 of M0v: a line break of a constant is drawn `↵`, a bidirectional control as its code in
/// `mark.invalid`; a text is cut at 12 cells, and its bar stands for its quotes (2.7).
#[test]
fn a_constant_shows_its_controls_by_their_signs() {
    let source = "labcraft 1\n\nuse string\n\nfn main(a: string) -> (y: string) {\n    y = string.concat(a, \"x\\ny\")\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let graph = graph(&checked, &names, "main.lcf");
    let node = &graph.nodes[0];
    assert_eq!(node.inputs[1].constant.as_ref().map(|constant| constant.text.as_str()), Some("\"x\ny\""));
    let sized = Sizer::new(false).size(node, None, None);
    let pills: Vec<String> = sized
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { runs, x, .. } if *x < 0 => Some(runs.iter().map(|run| run.text.as_str()).collect()),
            _ => None,
        })
        .collect();
    // Left of the block, the box: `x↵y` is 3 cells, under 12.
    assert_eq!(pills, ["x\u{21B5}y"]);
}

fn codes(drawn: &Drawn) -> Vec<Code> {
    match drawn {
        Drawn::NotDrawn(diagnostics) => diagnostics.iter().map(|diagnostic| diagnostic.code()).collect(),
        Drawn::Drawing(_) => Vec::new(),
    }
}

/// `LC7002` counts the nodes before anything is built (cli.md 7.6).
#[test]
fn a_function_with_too_many_nodes_is_not_drawn() {
    let (checked, names) = bench();
    let file = index_of(&checked, "main.lcf");
    assert_eq!(codes(&draw(&checked, file, &names, &ViewState::default(), &DiagramLimits { max_nodes: 3 })), [Code::Lc7002]);
    assert!(matches!(draw(&checked, file, &names, &ViewState::default(), &DiagramLimits { max_nodes: 4 }), Drawn::Drawing(_)));
    assert_eq!(crate::count_nodes(&checked, file, &names), Some(4));
    // A named constant that is a variant, or a function, is a node too: `a = Verdict.Pass` and `g = f`; `e = a` is not.
    let verdict = "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n";
    let f = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let main =
        "labcraft 1\n\nfn main() -> (v: Verdict, w: Verdict) {\n    a = Verdict.Pass\n    b = Verdict.Fail\n    g = f\n    v = a\n    w = b\n}\n";
    let (constants, names) = self::checked(&[("main.lcf", main), ("Verdict.lct", verdict), ("f.lcf", f)]);
    assert_eq!(crate::count_nodes(&constants, index_of(&constants, "main.lcf"), &names), Some(3));
}

/// `LC7002` counts the terminals of what it builds, a missing input included, and stops at the first one too many.
#[test]
fn a_function_with_too_many_terminals_is_not_drawn() {
    let five = "labcraft 1\n\nfn five(a: f64, b: f64, c: f64, d: f64, e: f64) -> (y: f64) {\n    y = a\n}\n";
    let main = "labcraft 1\n\nfn main() -> (y: f64) {\n    y1 = five()\n    y2 = five()\n    y = five()\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("five.lcf", five)]);
    let file = index_of(&checked, "main.lcf");
    // Three nodes of five missing inputs and one output: 18 terminals, over 3 × 5 = 15, under 4 × 5 = 20.
    let drawn = draw(&checked, file, &names, &ViewState::default(), &DiagramLimits { max_nodes: 3 });
    assert_eq!(codes(&drawn), [Code::Lc7002]);
    let Drawn::NotDrawn(diagnostics) = drawn else { panic!() };
    assert!(diagnostics[0].message.contains("more than 15 terminals, counted on its first 3 nodes"), "{}", diagnostics[0].message);
    assert!(matches!(draw(&checked, file, &names, &ViewState::default(), &DiagramLimits { max_nodes: 4 }), Drawn::Drawing(_)));
    // The bench: `open` 3 inputs (`timeout` at its place) and 2 outputs, `query_f64` 3 and 3, `close` 2 and 1, `add` 2
    // and 1: 17.
    let (checked, names) = bench();
    let file = &checked.files[index_of(&checked, "main.lcf")];
    let function = function_of(file).unwrap();
    let orders = orders_of(file, function, &names);
    assert!(Builder::new(&checked, file, &names).graph(function, &orders, 17).is_ok());
    let Err(crate::graph::TooLarge(counts)) = Builder::new(&checked, file, &names).graph(function, &orders, 16) else { panic!() };
    assert_eq!((counts.nodes, counts.terminals), (4, 17));
}

/// Notation 3.1: a construction of constants is folded in the viewer, a variant among its constants; an exported image
/// shows its block (cli.md 7.2), which is the default view state.
#[test]
fn a_construction_of_constants_is_folded_only_in_the_viewer() {
    let verdict = "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n";
    let p = "labcraft 1\n\ntype P = struct { low: f64[V], v: Verdict }\n";
    let main = "labcraft 1\n\nfn main() -> (p: P) {\n    p = P { low: 1 V, v: Verdict.Pass }\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("Verdict.lct", verdict), ("P.lct", p)]);
    let file = &checked.files[index_of(&checked, "main.lcf")];
    let function = function_of(file).unwrap();
    let orders = orders_of(file, function, &names);
    let exported = Builder::new(&checked, file, &names).graph(function, &orders, u64::MAX).unwrap();
    assert!(matches!(&exported.nodes[0].kind, Kind::Construction { ty, .. } if ty == "P"));
    assert_eq!(exported.nodes[0].inputs.iter().map(|input| input.name.as_str()).collect::<Vec<_>>(), ["low", "v"]);
    let none = ViewState::default();
    let viewer = Builder::new(&checked, file, &names).folding(&none).graph(function, &orders, u64::MAX).unwrap();
    assert!(matches!(&viewer.nodes[0].kind, Kind::Constant { name, value, literal: None, .. } if name == "p" && value.text == "P {\u{2026}}"));
}

/// Notation 3.2: the name is in the centre of the block, which a band never widens.
#[test]
fn a_name_is_centred_on_its_block() {
    let (checked, names) = bench();
    let graph = graph(&checked, &names, "main.lcf");
    let node = graph.nodes.iter().find(|node| node.key == "dmm").unwrap();
    let wide = labcraft_types::text::ShownText::plain("dmm_driver");
    let sized = Sizer::new(false).size(node, Some(&wide), None);
    // 40 wide; `open`, 4 cells at 9, 4 × 1233 × 9 / 2048 = 21.674, 2167 hundredths: it starts at 2000 - 2167 / 2, 917.
    let starts: Vec<i64> = sized
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { x, runs, .. } if runs.iter().all(|run| run.token == "node.title") => Some(*x),
            _ => None,
        })
        .collect();
    assert_eq!(starts, [917]);
}

const ICON_OF_F: &str = "labcraft 1

fn f(x: f64) -> (y: f64) {
    y = x
}

icon 32 {
    rect (1.5, 2) (30, 3e1)
    circle (16, 16) 1_0
    path \"M1 1 L2.5 2.5 L3.5 3.5 L4.5 4.5 L5.5 5.5 L6.5 6.5 L7.5 7.5 L8.5 8.5 L9.5 9.5 L10.5 10.5 L11.5 11.5 L12.5 12.5 L13.5 13.5 L14.5 14.5 L15.5 15.5 L16.5 16.5 L17.5 17.5 L18.5 18.5 L19.5 19.5 L20.5 20.5 L21.5 21.5 L22.5 22.5 L23.5 23.5 L24.5 24.5 L25.5 25.5 L26.5 26.5 L27.5 27.5 L28.5 28.5 L29.5 29.5 L30.5 30.5 Z\"
}
";

/// An icon is in the SVG once, however many calls show it, in the numbers its file writes, without an exponent; its path
/// as written, whatever its length (spec 11.1).
#[test]
fn an_icon_is_written_once() {
    let main = "labcraft 1\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    y = f(x)\n    z = f(x)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("f.lcf", ICON_OF_F)]);
    let file = index_of(&checked, "main.lcf");
    let Drawn::Drawing(drawing) = draw(&checked, file, &names, &ViewState::default(), &DiagramLimits::default()) else { panic!() };
    assert_eq!(drawing.icons.len(), 1);
    let text = svg(&drawing, crate::Theme::Both);
    assert_eq!(text.matches("<symbol ").count(), 1);
    assert_eq!(text.matches("<use href=\"#icon-").count(), 2);
    // From (1.5, 2) to (30, 30): 28.5 wide, 28 high.
    assert!(text.contains("<rect x=\"1.5\" y=\"2\" width=\"28.5\" height=\"28\""), "{text}");
    assert!(text.contains("<circle cx=\"16\" cy=\"16\" r=\"10\""), "{text}");
    let path = ICON_OF_F.split('"').nth(1).unwrap();
    assert!(path.chars().count() > 200);
    assert!(text.contains(&format!("d=\"{path}\"")));
}

/// A library `dev`, which `use` finds and `check` does not check, with these files; and the graph of a `main` that calls
/// each of its functions `a`, `f`, `g`, whichever it has.
struct Dev(Vec<(&'static str, String)>);

impl Libraries for Dev {
    fn find(&self, name: &str, _: Origin) -> Found {
        if name != "dev" {
            return Found::NotFound;
        }
        let mut library = LibrarySource::new("dev".to_owned(), "dev".to_owned(), Origin::Project);
        library.files.extend(self.0.iter().map(|(shown, text)| source(shown, text)));
        Found::Library(Box::new(library))
    }
}

/// The icon of each call of `main`, by the name of its function, as many shapes as it draws; `None` for the label.
fn icons_through(dev: &Dev, calls: &str) -> Vec<(String, Option<usize>)> {
    let main = format!("labcraft 1\n\nuse dev\n\nfn main(x: f64) -> () {{\n{calls}}}\n");
    let mut names = Interner::new();
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    root.files.push(source("main.lcf", &main));
    let checked = check(root, dev, &mut names, &Limits::default());
    // Only the folder given is kept: the files of `dev`, which hold the icons, are not.
    assert_eq!(checked.files.len(), 1);
    let graph = graph(&checked, &names, "main.lcf");
    let mut icons: Vec<(String, Option<usize>)> = graph
        .nodes
        .iter()
        .filter_map(|node| match &node.kind {
            Kind::Call { qualified, icon, .. } => Some((qualified.clone(), icon.map(|icon| icon.items.len()))),
            _ => None,
        })
        .collect();
    icons.sort();
    icons
}

fn function_with(name: &str, icon: &str) -> String {
    format!("labcraft 1\n\nfn {name}(x: f64) -> (y: f64) {{\n    y = x\n}}\n{icon}")
}

/// Spec 11.1: each call shows the icon of its function, from whatever library: one found by `use`, which is not checked
/// and whose files are not kept, too (`visa`, a `--lib-path`). Each icon goes to the function of its own file, among
/// several, before and after it in the order of the files: `a` has none, `f` three shapes, `g` one.
#[test]
fn a_call_shows_the_icon_of_a_function_of_another_library() {
    let dev = Dev(vec![
        ("a.lcf", function_with("a", "")),
        ("f.lcf", ICON_OF_F.to_owned()),
        ("g.lcf", function_with("g", "\nicon 32 {\n    circle (16, 16) 8\n}\n")),
    ]);
    let icons = icons_through(&dev, "    p = dev.a(x)\n    q = dev.f(x)\n    r = dev.g(x)\n");
    assert_eq!(icons, [("dev.a".to_owned(), None), ("dev.f".to_owned(), Some(3)), ("dev.g".to_owned(), Some(1))]);
}

/// Spec 11.1: an icon that `check` refuses (`LC5008`), or one past its bounds (256 shapes, 64 KiB or 4 096 segments of
/// path), gives way to the label at every call, from a library that is not checked too, which nobody judged.
#[test]
fn a_call_shows_the_label_for_an_icon_refused() {
    let shapes = |count: usize| format!("\nicon 32 {{\n{}}}\n", "    circle (16, 16) 8\n".repeat(count));
    let path = |path: String| format!("\nicon 32 {{\n    path \"{path}\"\n}}\n");
    for (icon, shown) in [
        (shapes(256), Some(256)),
        (shapes(257), None),
        ("\nicon 0 {\n    circle (16, 16) 8\n}\n".to_owned(), None),
        (path("M0 0 Q".to_owned()), None),
        ("\nicon 32 {\n    circle (16, 16) nan\n}\n".to_owned(), None),
        ("\nicon 32 {\n    circle (16, 16) 0\n}\n".to_owned(), None),
        ("\nicon 32 {\n    circle (16, 16) 8 accent wire.nothing\n}\n".to_owned(), None),
        // The colours of the states of the viewer (decisions of the owner, 2026-11-13).
        ("\nicon 32 {\n    circle (16, 16) 8 accent select.stroke\n}\n".to_owned(), None),
        ("\nicon 32 {\n    circle (16, 16) 8 accent node.active\n}\n".to_owned(), None),
        ("\nicon 32 {\n    circle (16, 16) 8 accent wire.error\n}\n".to_owned(), Some(1)),
        (path(format!("M0 0{}", " L1 1".repeat(4095))), Some(1)),
        (path(format!("M0 0{}", " L1 1".repeat(4096))), None),
        (path(format!("M0 0{}", " ".repeat(65_536))), None),
    ] {
        let dev = Dev(vec![("f.lcf", function_with("f", &icon))]);
        assert_eq!(icons_through(&dev, "    y = dev.f(x)\n"), [("dev.f".to_owned(), shown)], "{icon:.80}");
    }
}

/// A coordinate far off the grid is drawn as a million, without an exponent: the icon is cut to its grid anyway.
#[test]
fn an_icon_number_has_no_exponent() {
    // In hundredths, as every number of the SVG (cli.md 7.2).
    assert_eq!(crate::size::icon_number("3e1", false), 3000);
    assert_eq!(crate::size::icon_number("1_000.5", true), -100_050);
    assert_eq!(crate::size::icon_number("1e300", false), 100_000_000);
    assert_eq!(crate::size::icon_number("0.004", false), 0);
    assert_eq!(crate::size::icon_number("0.006", false), 1);
}

/// Extra inputs that `check` refuses are drawn by the rules of 11.2, as on any block with a section: `a` on the first
/// place, `b` on the last, the others on the free places from the top. The D grows by two places at a time, `last` and
/// `middle` counted on the grown side.
#[test]
fn a_d_holds_all_its_inputs() {
    let source = "labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64) -> (y: f64) {\n    y = core.add(a, b, a, b, a)\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let graph = graph(&checked, &names, "main.lcf");
    let sized = Sizer::new(false).size(&graph.nodes[0], None, None);
    // Five inputs on three places: two more, five, 48 high; `b` on the last, 40.
    assert_eq!(sized.height, 4800);
    let ys: Vec<i64> = sized.inputs.iter().map(|&(_, y)| y).collect();
    assert_eq!(ys, [800, 4000, 1600, 2400, 3200]);
    assert_eq!(sized.outputs, [(1600, 2400)]);
}

/// Notation 3.2: targets too many for the one value of a primitive, an error that is still drawn, give it outputs on the
/// free places of its right side, by the rules of 11.2, never two on one point (a case of the fuzzing of `diagram`).
#[test]
fn the_outputs_too_many_of_a_d_take_places() {
    let size_of = |targets: &str, style: &crate::style::Style| {
        let outputs: Vec<String> = targets.split(", ").map(|name| format!("{name}: f64")).collect();
        let source =
            format!("labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64) -> ({}) {{\n    {targets} = core.add(a, b)\n}}\n", outputs.join(", "));
        let (checked, names) = checked(&[("main.lcf", &source)]);
        let graph = graph(&checked, &names, "main.lcf");
        let sizer = Sizer::new(false);
        crate::style::scope(&std::sync::Arc::new(style.clone()), || sizer.size(&graph.nodes[0], None, None))
    };
    let defaults = crate::style::Style::default();
    let two = size_of("y, z", &defaults);
    assert_eq!((two.width, two.height), (1600, 3200));
    // `result` on the middle, the other on the first free place, 8. 32 high, the body runs from 4 to 28, and its cut
    // from (8, 4) to (16, 12), straight between the arcs of its corners (0.83 each way): 8 crosses it at 12, 4 inside.
    assert_eq!(two.outputs, [(1600, 1600), (1200, 800)]);
    assert_eq!(two.inputs, [(0, 800), (0, 2400)]);
    // Four targets on three places: two more, five, 48 high; `result` on the middle, 24, the others on 8, 16 and 32.
    let four = size_of("w, x, y, z", &defaults);
    assert_eq!(four.height, 4800);
    assert_eq!(four.outputs, [(1600, 2400), (1200, 800), (1600, 1600), (1600, 3200)]);
    // A cut of 16, tried with `--style`: never two outputs on one point, whatever the outline does. The cut is at most
    // half the width, 8, so the output at 8 is on the straight part of the cut, at 8 + 4 = 12, 4 inside the box, which
    // the guard of 11.4 still allows: the D is drawn.
    let mut tried = defaults.clone();
    tried.numbers.chamfer = 1600;
    let cut = size_of("y, z", &tried);
    assert_ne!(cut.outputs.first(), cut.outputs.get(1));
    assert!(cut.shapes.iter().any(|shape| matches!(shape, Shape::Outline { .. })), "{:?}", cut.outputs);
    assert_eq!(cut.outputs, [(1600, 1600), (1200, 800)]);
    // `with_unit` and its long unit, 64 wide, with two targets: its one place on the right holds one, so it grows by two
    // places, 32 high. Its body runs from 4 to 28, so the cut of 16 is at most half of 24, 12, from (52, 4) to (64, 16),
    // and the output at 8 lies on it at 52 + 4 = 56, 8 inside the box: a guard of 11.4 breaks, and the block is drawn
    // ordinary, its outputs on its right edge, none off the block.
    let source = "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (y: f64[kg/(m*s)], z: f64[kg/(m*s)]) {\n    y, z = core.with_unit(a, [kg/(m*s)])\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let graph = graph(&checked, &names, "main.lcf");
    let sizer = Sizer::new(false);
    let wide = crate::style::scope(&std::sync::Arc::new(tried), || sizer.size(&graph.nodes[0], None, None));
    assert_eq!((wide.width, wide.height), (6400, 3200));
    assert!(!wide.shapes.iter().any(|shape| matches!(shape, Shape::Outline { .. })), "{:?}", wide.outputs);
    assert_eq!(wide.outputs, [(6400, 1600), (6400, 800)]);
}

/// Notation 3.2: the band of a construction is inside it, at its top, and its label in the middle of what the band
/// leaves; a variant constructor, two lines under a band, grows by two places.
#[test]
fn the_band_of_an_oblong_is_inside() {
    let ty = "labcraft 1\n\ntype StepResult = struct { name: string, ok: bool }\n";
    let reading = "labcraft 1\n\ntype Reading = enum { Value(f64), Missing }\n";
    let main = "labcraft 1\n\nuse results_log\n\nfn main(x: f64, s: string, b: bool) -> (r: results_log.StepResult, v: results_log.Reading) {\n    r = results_log.StepResult { name: s, ok: b }\n    v = results_log.Reading.Value(x)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("results_log/StepResult.lct", ty), ("results_log/Reading.lct", reading)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let bands = crate::bands(&graph);
    let sizer = Sizer::new(false);
    let sized = |key: &str| {
        let index = graph.nodes.iter().position(|node| node.key == key).unwrap();
        sizer.size(&graph.nodes[index], bands[index].as_ref(), None)
    };
    let construction = sized("r");
    // 12 of band, a line of 9 (2384 × 9 / 2048 = 10.48) with 8 above and below: 38.48, so the square of 40.
    assert_eq!((construction.height, construction.above), (4000, 0));
    let band = construction.shapes.iter().find(|shape| matches!(shape, Shape::Rect { paint, .. } if paint.fill_token() == Some("band.fill")));
    assert!(matches!(band, Some(Shape::Rect { x: 0, y: 0, height: 1200, .. })), "{band:?}");
    // The label in the middle of what the band leaves, 12 to 40: at 26.
    let label = construction.shapes.iter().find_map(|shape| match shape {
        Shape::Text { y, runs, .. } if runs.iter().any(|run| run.text == "StepResult") => Some(*y),
        _ => None,
    });
    let baseline = |middle: i64| match crate::size::Text::new("StepResult", 40, crate::size::label_size()).centred(0, middle, "node.title") {
        Shape::Text { y, .. } => y,
        _ => 0,
    };
    assert_eq!(label, Some(baseline(2600)));
    // A variant constructor: 12, two lines (20.95) and 16, 48.95, rounded up to the grid: 56.
    assert_eq!(sized("v").height, 5600);
}

/// Two libraries whose bands would read the same show their full path, and cut in the middle when they still do
/// (notation 3.2).
#[test]
fn bands_that_read_the_same_show_more() {
    let f = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let main = "labcraft 1\n\nuse measurement_a\nuse measurement_b\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    y = measurement_a.f(x)\n    z = measurement_b.f(x)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("measurement_a/f.lcf", f), ("measurement_b/f.lcf", f)]);
    let graph = graph(&checked, &names, "main.lcf");
    let bands: Vec<String> = crate::bands(&graph).into_iter().map(|band| band.unwrap().text()).collect();
    // In a block of 40: 40 less 5 on each side, 30; at 9 a cell is 1233 × 9 / 2048 = 5.42, 5 cells are 27.09, 6 are
    // 32.51: 5 cells. `meas…` for both; the full path is the same; in the middle, 2 cells, `…`, 2 cells.
    assert_eq!(bands, ["me\u{2026}_a", "me\u{2026}_b"]);
}

/// Notation 3.2: on a node with `after:`, the text of the band starts past the chevron on the top edge, 8 from the left
/// corner: half a terminal (3) beyond it and 2, at 13, so that it holds fewer cells; the chevron stays at (8, 0).
#[test]
fn the_band_keeps_clear_of_the_chevron_of_after() {
    let f = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let main = "labcraft 1\n\nuse results_log\n\nfn main(x: f64, z: f64) -> (y: f64, w: f64) {\n    y = results_log.f(x)\n    w = results_log.f(x, after: z)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("results_log/f.lcf", f)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let bands = crate::bands(&graph);
    let index = |key: &str| graph.nodes.iter().position(|node| node.key == key).unwrap();
    // 40 less 5 on each side, 30: 5 cells at 9 (27.09), `resu…`. With `after:`, 40 less 13 and 5, 22: 4 cells (21.67).
    assert_eq!(bands[index("y")].as_ref().unwrap().text(), "resu\u{2026}");
    assert_eq!(bands[index("w")].as_ref().unwrap().text(), "res\u{2026}");
    let sizer = Sizer::new(false);
    let sized = sizer.size(&graph.nodes[index("w")], bands[index("w")].as_ref(), None);
    assert_eq!(sized.order, Some((800, 0)));
    // `res…`, 4 cells, centred between 13 and 35: from 24 - 21.67 / 2 = 13.17 to 34.84, past the chevron, which ends at
    // 11, and short of the output terminal, which starts at 37.
    assert_eq!(band_span(&sized), Some((1317, 3484)));
}

/// Where the text of the band of a node starts and ends, in hundredths.
fn band_span(sized: &crate::size::Sized) -> Option<(i64, i64)> {
    sized.shapes.iter().find_map(|shape| match shape {
        Shape::Text { x, width, runs, .. } if runs.iter().any(|run| run.token == "band.text") => Some((*x, *x + *width)),
        _ => None,
    })
}

/// Notation 3.2 and 4.1: the brackets of an array terminal on the first line reach into the block, beside the band, and
/// its text keeps past them. Two dimensions: half a terminal (3), 2.5 per bracket and half its stroke of 1.2, 8.6, then
/// 2: 10.6 on each side.
#[test]
fn the_band_keeps_clear_of_the_brackets_of_an_array() {
    let f = "labcraft 1\n\nfn f(x: [[f64]]) -> (y: [[f64]]) {\n    y = x\n}\n";
    let main = "labcraft 1\n\nuse results_log\n\nfn main(x: [[f64]]) -> (y: [[f64]]) {\n    y = results_log.f(x)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("results_log/f.lcf", f)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let bands = crate::bands(&graph);
    // 40 less 21.2 is 18.8: 3 cells at 9 (16.25), `re…`.
    assert_eq!(bands[0].as_ref().unwrap().text(), "re\u{2026}");
    let sized = Sizer::new(false).size(&graph.nodes[0], bands[0].as_ref(), None);
    // Centred at 20: from 20 - 8.13 = 11.87 to 28.13, between 10.6 and 29.4.
    assert_eq!(band_span(&sized), Some((1187, 2813)));
}

/// Notation 3.2: the name of a node `always` without an icon is on one line, cut, between the band and the `▴`, which
/// it never meets: `query_f64` gives `query…`.
#[test]
fn the_name_of_an_always_node_is_on_one_line() {
    let (checked, names) = bench();
    let graph = graph(&checked, &names, "main.lcf");
    let sizer = Sizer::new(false);
    let band = labcraft_types::text::ShownText::plain("dev");
    let mut node = graph.nodes.iter().find(|node| node.key == "raw").unwrap().clone();
    node.always = true;
    let texts = |band: Option<&labcraft_types::text::ShownText>| -> Vec<(String, i64)> {
        sizer
            .size(&node, band, None)
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { y, runs, .. } if runs.iter().all(|run| run.token == "node.title") => {
                    Some((runs.iter().map(|run| run.text.as_str()).collect(), *y))
                }
                _ => None,
            })
            .collect()
    };
    // The baseline of a line of the name centred at `middle`.
    let baseline = |middle: i64| match crate::size::Text::new("query_f64", 6, crate::size::label_size()).centred(2000, middle, "node.title") {
        Shape::Text { y, .. } => y,
        _ => 0,
    };
    // The `▴` is centred 8 above the bottom, at 32, in a line of 2384 × 10 / 2048 = 11.64 at 10: that line starts at
    // 32 - 5.82 = 26.18. The name is centred between the band and it, (12 + 26.18) / 2 = 19.09; without a band, between
    // the top edge and it, 13.09. Its line, 10.48 high at 9, never reaches 26.18.
    for (band, middle) in [(Some(&band), 1909), (None, 1309)] {
        let texts = texts(band);
        // At most 6 cells: 5 of `query_f64`, `query`, and `…`; then the `▴`.
        assert_eq!(texts.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>(), ["query\u{2026}", "\u{25B4}"]);
        assert_eq!(texts[0].1, baseline(middle), "{texts:?}");
    }
}

/// Notation 3.2: a band is cut to the width of its block; an oblong is as wide as its label, so its band shows more.
#[test]
fn a_band_is_cut_to_the_width_of_its_block() {
    let ty = "labcraft 1\n\ntype StepResult = struct { name: string, ok: bool }\n";
    let f = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let main = "labcraft 1\n\nuse results_log\n\nfn main(x: f64, s: string, b: bool) -> (y: f64, r: results_log.StepResult) {\n    y = results_log.f(x)\n    r = results_log.StepResult { name: s, ok: b }\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("results_log/StepResult.lct", ty), ("results_log/f.lcf", f)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let bands = crate::bands(&graph);
    let band_of = |key: &str| {
        let index = graph.nodes.iter().position(|node| node.key == key).unwrap();
        bands[index].as_ref().unwrap().text()
    };
    // A block of 40 holds 5 cells at 9 (above): `resu…`.
    assert_eq!(band_of("y"), "resu\u{2026}");
    // `StepResult`, 10 cells at 9 (54.19) and 2 on each side, 58.19: 64 on the grid. 64 less 10 is 54, which holds 9
    // cells at 9 (48.77), not 10 (54.19): `results_…`, clear of the terminal of `name` beside the band.
    assert_eq!(band_of("r"), "results_\u{2026}");
}

/// A terminal shows the type of its parameter, not that of its argument: `timeout: duration` given `5 s` has no unit
/// badge, and `x: f64[V]` given `5 mV` shows `V` (the conversion is on the wire, notation 4.2).
#[test]
fn a_terminal_has_the_type_of_its_parameter() {
    let take = "labcraft 1\n\nfn take(x: f64[V], timeout: duration) -> (y: f64[V]) {\n    y = x\n}\n";
    let main = "labcraft 1\n\nfn main() -> (y: f64[V]) {\n    y = take(5 mV, 5 s)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("take.lcf", take)]);
    let graph = graph(&checked, &names, "main.lcf");
    let units: Vec<Option<&str>> = graph.nodes[0].inputs.iter().map(|input| input.unit.as_deref()).collect();
    assert_eq!(units, [Some("V"), None]);
}

/// The SVG names the function, its schema and each node, and its font, with the theme as CSS variables.
#[test]
fn the_svg_names_what_it_draws() {
    let (checked, names) = bench();
    let file = index_of(&checked, "main.lcf");
    let Drawn::Drawing(drawing) = draw(&checked, file, &names, &ViewState::default(), &DiagramLimits::default()) else { panic!() };
    let text = svg(&drawing, crate::Theme::Both);
    assert!(text.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
    assert!(text.contains(" font-family=\"Hack, DejaVu Sans Mono, Menlo, monospace\" data-schema=\"labcraft-diagram/1\" data-function=\"main\">"));
    assert!(text.contains("<g data-node=\"e3\"><title>dev.close</title>"));
    assert!(text.contains("@media (prefers-color-scheme: dark)"));
    assert!(text.contains("--wire-error: #AD3A0B;"));
    assert!(!svg(&drawing, crate::Theme::Dark).contains("@media"));
    // Nothing comes from the order in which names were read: another check, with names interned in another order first,
    // gives the same bytes.
    let mut other_names = Interner::new();
    for name in ["zz", "close", "e3", "dmm2", "value"] {
        other_names.intern(name);
    }
    let other = checked_with(&BENCH, &mut other_names);
    let Drawn::Drawing(again) = draw(&other, index_of(&other, "main.lcf"), &other_names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    assert_eq!(text, svg(&again, crate::Theme::Both));
}

/// A missing input keeps the place of its parameter: `three(b: x)` has `a`, `b`, `c`, the first and last missing.
#[test]
fn a_missing_input_keeps_its_place() {
    let three = "labcraft 1\n\nfn three(a: f64, b: f64, c: f64) -> (y: f64) {\n    y = a\n}\n";
    let main = "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    y = three(b: x)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("three.lcf", three)]);
    let graph = graph(&checked, &names, "main.lcf");
    assert_eq!(graph.nodes[0].inputs.iter().map(|input| input.name.as_str()).collect::<Vec<_>>(), ["a", "b", "c"]);
}

/// A function called alone has the outputs of its signature, and `core.call` written alone those of the function it calls
/// (`Resolved::outputs_of`).
#[test]
fn a_call_written_alone_has_the_outputs_of_its_callee() {
    let f0 = "labcraft 1\n\nfn f0(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    core.call(f0, x)\n    f0(x)\n    y = x\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("f0.lcf", f0)]);
    assert!(checked.report.diagnostics().is_empty());
    let graph = graph(&checked, &names, "main.lcf");
    let outputs: Vec<Vec<Base>> = graph.nodes.iter().map(|node| node.outputs.iter().map(|output| output.family.base).collect()).collect();
    assert_eq!(outputs, [vec![Base::Number], vec![Base::Number]]);
}

/// A `match` unfolded is a frame with its header, cut at 40 cells, and a box per arm titled by its patterns, `_` written
/// `other` (notation 5.2).
#[test]
fn a_match_is_a_frame_with_its_arms() {
    let main = "labcraft 1\n\nfn main(c: i32) -> (v: f64) {\n    v = match c {\n        1 => yield 1.0\n        _ => yield 2.0\n    }\n}\n";
    let long =
        main.replace("(c: i32)", "(a_very_long_name_for_a_channel_number: i32)").replace("match c", "match a_very_long_name_for_a_channel_number");
    let (checked, names) = checked(&[("main.lcf", &long)]);
    let file = index_of(&checked, "main.lcf");
    let Drawn::Drawing(drawing) = draw(&checked, file, &names, &ViewState::default(), &DiagramLimits::default()) else { panic!() };
    let group = drawing.groups.iter().find(|group| group.node == "v").unwrap();
    let texts: Vec<String> = group
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect()),
            _ => None,
        })
        .collect();
    // `match a_very_long_name_for_a_channel_number` is 44 cells: 39 of them and `…`.
    assert_eq!(texts[0], "match a_very_long_name_for_a_channel_nu\u{2026}");
    // Each arm a group of its own, `data-arm`, written as its tab (cli.md 7.2).
    let arms: Vec<&str> = drawing.groups.iter().filter_map(|group| group.arm.as_deref()).collect();
    assert_eq!(arms, ["1", "other"]);
    let svg = svg(&drawing, crate::Theme::Light);
    assert!(svg.contains("<g data-arm=\"1\">") && svg.contains("<g data-arm=\"other\">"));
}

/// An `events` is drawn as a `match` without a selector (decision of the owner, 2026-12-08): a frame headed `events`, a box per
/// arm titled by its source as the text writes it; a notifier enters it by its name and the duration of its `timeout` as
/// `timeout`, an element by no wire (spec 6.5).
#[test]
fn an_events_is_a_frame_with_an_arm_per_source() {
    let main = "labcraft 1\n\nfn main(quit: notifier<bool>) -> (y: f64) {\n    y = events {\n        level(v) => yield v\n        quit => yield 0.0\n        timeout 1 s => yield 1.0\n    }\n}\n\npanel {\n    control level: numeric(default: 0.0)\n}\n";
    let drawing = drawing_of(main);
    let group = drawing.groups.iter().find(|group| group.node == "y").unwrap();
    let header = group.shapes.iter().find_map(|shape| match shape {
        Shape::Text { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect::<String>()),
        _ => None,
    });
    assert_eq!(header.as_deref(), Some("events"));
    let arms: Vec<&str> = drawing.groups.iter().filter_map(|group| group.arm.as_deref()).collect();
    assert_eq!(arms, ["level(v)", "quit", "timeout 1 s"]);
    let (checked, names) = checked(&[("main.lcf", main)]);
    let graph = graph(&checked, &names, "main.lcf");
    let inputs: Vec<&str> = graph.nodes[0].inputs.iter().map(|input| input.name.as_str()).collect();
    assert_eq!(inputs, ["quit", "timeout"]);
}

/// Three sources of an `events` (notation 5.3): an element, two notifiers written after it, `b` before `a`, and a
/// `timeout` between them; the arm of the element reads `k` from outside, and the arm of `b` sends to `a`.
const EVENTS: &str = "labcraft 1\n\nuse notifier\n\nfn main(a: notifier<bool>, b: notifier<bool>, k: f64) -> (y: f64, err: error) {\n    y, err = events {\n        level(v) => yield (k, none)\n        b(x) => {\n            e = notifier.send(a, x)\n            yield (1.0, e)\n        }\n        timeout 1 s => yield (0.0, none)\n        a => yield (2.0, none)\n    }\n}\n\npanel {\n    control level: numeric(default: 0.0)\n}\n";

/// The wire of the notifier of an arm is named `y.source.a` for the commands, and `y.a` for an entry of `layout`; no wire is
/// drawn to it, and no node goes into it (commands.md 9.2, spec 11; decisions of the owner, 2026-12-09, #666).
#[test]
fn the_notifier_of_an_arm_is_named_by_its_source() {
    let drawing = drawing_of(EVENTS);
    let wires: Vec<&crate::WireOf> = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).collect();
    for value in ["a", "b"] {
        let source = format!("{value} -> y.source.{value}");
        let named = labcraft_types::WireName::new(source.as_str());
        let wire = wires.iter().find(|wire| wire.named.contains(&named)).unwrap_or_else(|| panic!("{source}"));
        let rank = wire.entries.iter().position(|entry| entry.as_deref() == Some(format!("{value} -> y.{value}").as_str()));
        let rank = rank.unwrap_or_else(|| panic!("{:?}", wire.entries));
        assert_eq!(wire.arm_sources.get(rank), Some(&Some(source.clone())), "{value}");
        assert!(!drawing.ports.iter().any(|port| port.name == source), "{source}");
    }
    // `k` enters by its notch: no source.
    assert!(wires.iter().filter(|wire| wire.value == "k").all(|wire| wire.arm_sources.iter().all(Option::is_none)));
}

/// A `yield` is named with its arm when its name alone names another wire too: the same value yielded by two arms to one
/// output (`z -> w`), or the value that the selector reads (`x -> m.0`, also `x -> m`); else alone (`z -> k`) (commands.md 9.2,
/// #666).
#[test]
fn a_yield_is_named_with_its_arm_when_its_name_alone_names_another_wire() {
    let main = "labcraft 1\n\nfn main(x: i64, z: i64) -> (m: i64, k: i64, w: i64) {\n    m = match x {\n        1 => yield x\n        _ => yield 0\n    }\n    k = match x {\n        1 => yield z\n        _ => yield 0\n    }\n    w = match x {\n        1 => yield z\n        _ => yield z\n    }\n}\n";
    let drawing = drawing_of(main);
    let named: Vec<labcraft_types::WireName> =
        drawing.groups.iter().filter_map(|group| group.wire.as_ref()).flat_map(|wire| wire.named.clone()).collect();
    let alone = labcraft_types::WireName::new;
    let in_arm = labcraft_types::WireName::in_arm;
    for wire in [alone("x -> m.0"), in_arm("x -> m", "1"), alone("x -> k.0"), alone("z -> k"), in_arm("z -> w", "1"), in_arm("z -> w", "_")] {
        assert!(named.contains(&wire), "{wire} in {named:?}");
    }
    for wire in [alone("x -> m"), in_arm("z -> k", "1"), alone("z -> w")] {
        assert!(!named.contains(&wire), "{wire} in {named:?}");
    }
}

/// The mark of an `events` is an hourglass, two triangles point to point (notation 5.3), and its edge that of a choice.
#[test]
fn the_mark_of_an_events_is_an_hourglass() {
    let drawing = drawing_of(EVENTS);
    let group = drawing.groups.iter().find(|group| group.node == "y").unwrap();
    let marks: Vec<&Vec<(i64, i64)>> = group
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            // In lines of 1.5, unfilled: not a terminal.
            Shape::Poly { points, closed: true, paint } if points.len() == 4 && paint.fill.is_none() && paint.width == 150 => Some(points),
            _ => None,
        })
        .collect();
    assert_eq!(marks.len(), 1);
    // Its two bases, the top then the bottom, and the two lines that cross between them.
    let points = marks[0];
    assert!(points[0].1 == points[1].1 && points[2].1 == points[3].1 && points[0].1 < points[2].1);
    assert!(points[0].0 == points[2].0 && points[1].0 == points[3].0);
}

/// The terminals of an `events` (notation 5.3): its notifiers in the order of the arms, the first in the middle of its
/// header and the next a place (24) below, its `timeout` a place below them with its constant on a pill; `k`, which an
/// arm reads, at its notch in that arm, which starts below them; `a`, waited on by one arm and read by another, by its
/// terminal alone: one wire outside.
#[test]
fn the_terminals_of_an_events_stand_a_place_apart_from_its_header() {
    let drawing = drawing_of(EVENTS);
    let structure = drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap();
    let top = drawing.placed[structure].y;
    let at = |name: &str| {
        let hints: Vec<i64> = drawing
            .hints
            .iter()
            .filter(|hint| hint.placed == Some(structure) && hint.text.starts_with(&format!("{name}: ")))
            .map(|hint| hint.y + hint.height / 2 - top)
            .collect();
        assert_eq!(hints.len(), 1, "{name}");
        hints[0]
    };
    assert_eq!((at("b"), at("a"), at("timeout")), (1200, 3600, 6000));
    let k = at("k");
    assert!(k >= 6000 + 2400, "{k}");
    let group = drawing.groups.iter().find(|group| group.node == "y").unwrap();
    assert!(
        group
            .shapes
            .iter()
            .any(|shape| matches!(shape, Shape::Text { runs, .. } if runs.iter().map(|run| run.text.as_str()).collect::<String>() == "1 s"))
    );
    let (checked, names) = checked(&[("main.lcf", EVENTS)]);
    let graph = graph(&checked, &names, "main.lcf");
    let inputs: Vec<&str> = graph.nodes[0].inputs.iter().map(|input| input.name.as_str()).collect();
    assert_eq!(inputs, ["b", "a", "timeout", "k"]);
    // Outside: `a`, `b` and `k` to the structure, and its two outputs; no second wire for `a`.
    let outer: Vec<&str> = graph.bodies[0].wires.iter().map(|wire| wire.name.as_str()).collect();
    assert_eq!(outer.iter().filter(|&&name| name == "a").count(), 1, "{outer:?}");
}

/// Five notifiers and a `timeout`: their terminals from 12 to 132 under the top of the frame, a place apart; the arms
/// start a place below the last, so that the notch of `k`, in the second arm, stands below them, unfolded and in tabs,
/// and the frame holds them all (notation 5.3).
#[test]
fn the_arms_of_an_events_start_below_its_terminals() {
    let main = "labcraft 1\n\nfn main(a: notifier<bool>, b: notifier<bool>, c: notifier<bool>, d: notifier<bool>, f: notifier<bool>, k: f64) -> (y: f64) {\n    y = events {\n        a => yield 0.0\n        b => yield k\n        c => yield 0.0\n        d => yield 0.0\n        f => yield 0.0\n        timeout 1 s => yield 0.0\n    }\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    for tabs in [false, true] {
        let Drawn::Drawing(drawing) =
            draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState { tabs, ..ViewState::default() }, &DiagramLimits::default())
        else {
            panic!()
        };
        let structure = drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap();
        let frame = &drawing.placed[structure];
        let at = |name: &str| {
            drawing
                .hints
                .iter()
                .find(|hint| hint.placed == Some(structure) && hint.text.starts_with(&format!("{name}: ")))
                .map(|hint| hint.y + hint.height / 2 - frame.y)
                .unwrap()
        };
        let terminals: Vec<i64> = ["a", "b", "c", "d", "f", "timeout"].map(at).to_vec();
        assert_eq!(terminals, [1200, 3600, 6000, 8400, 10800, 13200], "tabs: {tabs}");
        assert!(at("k") > 13200 + 2400, "tabs: {tabs}, k at {}", at("k"));
        assert!(frame.height > 13200 + 2400, "tabs: {tabs}");
    }
}

/// A terminal on the header that reads a field carries the field, not the value: an arm that reads the value has a
/// wire of its own, which crosses the frame at its notch (notation 5, 5.3), for an `events` as for a `match`.
#[test]
fn a_terminal_that_reads_a_field_is_not_the_notch_of_its_value() {
    let settings = "labcraft 1\n\ntype Settings = struct {\n    period: duration,\n    limit: f64,\n    mode: i32,\n}\n";
    for main in [
        "labcraft 1\n\nfn main(cfg: Settings) -> (y: f64) {\n    y = events {\n        timeout cfg.period => yield cfg.limit\n    }\n}\n",
        "labcraft 1\n\nfn main(cfg: Settings) -> (y: f64) {\n    y = match cfg.mode {\n        1 => yield cfg.limit\n        _ => yield 0.0\n    }\n}\n",
    ] {
        let (checked, names) = checked(&[("main.lcf", main), ("Settings.lct", settings)]);
        assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
        let graph = graph(&checked, &names, "main.lcf");
        let inputs: Vec<&str> = graph.nodes[0].inputs.iter().map(|input| input.name.as_str()).collect();
        assert_eq!(inputs.len(), 2, "{main}: {inputs:?}");
        assert_eq!(inputs[1], "cfg", "{main}");
    }
}

/// An `events` without a notifier or a `timeout` has no terminal on its header: an outer value that an arm reads enters
/// at its notch, not where the selector of a `match` stands (notation 5.3).
#[test]
fn an_events_has_no_selector() {
    let main = "labcraft 1\n\nfn main(k: f64) -> (y: f64) {\n    y = events {\n        level(v) => yield v\n        stop => yield k\n    }\n}\n\npanel {\n    control level: numeric(default: 0.0)\n    control stop: button\n}\n";
    let drawing = drawing_of(main);
    let structure = drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap();
    let hint = drawing.hints.iter().find(|hint| hint.placed == Some(structure) && hint.text.starts_with("k: ")).unwrap();
    assert!(hint.y + hint.height / 2 - drawing.placed[structure].y > 2400);
}

/// The title of an arm that waits on a notifier is in the colour of channels, unfolded and in tabs, its tab shown or not;
/// the others keep theirs (notation 5.3).
#[test]
fn the_title_of_an_arm_on_a_notifier_is_in_the_colour_of_channels() {
    let ink = |shapes: &[Shape], text: &str| {
        shapes.iter().find_map(|shape| match shape {
            Shape::Text { runs, .. } if runs.iter().map(|run| run.text.as_str()).collect::<String>() == text => runs.first().map(|run| run.token),
            _ => None,
        })
    };
    // An outer value of a long name, so that the arms are wide enough for the four tabs, rather than a selector (5.2).
    let events = EVENTS.replace("k: f64", "outer_level: f64").replace("(k, none)", "(outer_level, none)");
    let unfolded = drawing_of(&events);
    let title = |arm: &str| unfolded.groups.iter().filter(|group| group.arm.as_deref() == Some(arm)).find_map(|group| ink(&group.shapes, arm));
    assert_eq!(title("b(x)"), Some("wire.channel"));
    assert_eq!(title("a"), Some("wire.channel"));
    assert_eq!(title("level(v)"), Some("ink.muted"));
    let (checked, names) = checked(&[("main.lcf", &events)]);
    let Drawn::Drawing(tabs) =
        draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState { tabs: true, ..ViewState::default() }, &DiagramLimits::default())
    else {
        panic!()
    };
    // Its tabs leave the room of the `+`, and no longer hold: the title of the selector, with the arm it shows.
    assert!(tabs.tabs.iter().all(|tab| tab.kind != crate::TabKind::Tab));
    let title = |arm: &str| tabs.tabs.iter().find(|tab| tab.caption == arm && tab.kind == crate::TabKind::Name).map(|tab| ink(&tab.shown, arm));
    assert_eq!(title("b(x)"), Some(Some("wire.channel")));
    assert_eq!(title("level(v)"), Some(Some("node.title")));
    // Three arms, whose tabs hold: each tab shown and not.
    let three = "labcraft 1\n\nfn main(a: notifier<bool>, b: notifier<bool>, k: f64) -> (y: f64) {\n    y = events {\n        level(v) => yield k\n        b(x) => yield 1.0\n        a => yield 2.0\n    }\n}\n\npanel {\n    control level: numeric(default: 0.0)\n}\n";
    let (held, held_names) = self::checked(&[("main.lcf", three)]);
    let Drawn::Drawing(tabs) =
        draw(&held, index_of(&held, "main.lcf"), &held_names, &ViewState { tabs: true, ..ViewState::default() }, &DiagramLimits::default())
    else {
        panic!()
    };
    let tab = |arm: &str| {
        tabs.tabs.iter().find(|tab| tab.caption == arm && tab.kind == crate::TabKind::Tab).map(|tab| (ink(&tab.shown, arm), ink(&tab.other, arm)))
    };
    assert_eq!(tab("b(x)"), Some((Some("wire.channel"), Some("wire.channel"))));
    assert_eq!(tab("level(v)"), Some((Some("node.title"), Some("ink.muted"))));
}

/// The grid of an icon is the `viewBox` of its symbol, its width then its height; a grid not written in decimal digits
/// (`3_2`) or past its bounds (`4`), which `check` refuses (`LC5008`), gives way to the label (11.1).
#[test]
fn the_grid_of_an_icon_is_the_view_box_of_its_symbol() {
    let main = "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    y = f(x)\n}\n";
    for (grid, view_box) in [("icon 32", Some("0 0 32 32")), ("icon 48 32", Some("0 0 48 32")), ("icon 3_2", None), ("icon 4", None)] {
        let f = ICON_OF_F.replace("icon 32", grid);
        let (checked, names) = checked(&[("main.lcf", main), ("f.lcf", &f)]);
        let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
            panic!()
        };
        let text = svg(&drawing, crate::Theme::Both);
        assert_eq!(text.matches("<symbol ").count(), usize::from(view_box.is_some()), "{grid}");
        if let Some(view_box) = view_box {
            assert!(text.contains(&format!("viewBox=\"{view_box}\" overflow=\"hidden\">")), "{grid}");
        }
    }
}

/// A grid is drawn whole, scaled to fit what the band leaves and centred (spec 11.1, notation 3.2, #580), worked out by
/// hand: a block of 40 × 32 (`top 4`, `left 3`) under a band of 12 leaves 40 × 20. A grid of 48 × 32 at 20 / 32 is
/// 30 × 20, 5 in from each side; a square grid 20 × 20, 10 in, as before; a grid of 16 × 32 10 × 20, 15 in; a grid of
/// 80 × 32 at 40 / 80 is 40 × 16, 2 down from the band.
#[test]
fn a_grid_that_is_not_square_is_scaled_to_fit_and_centred() {
    let main = "labcraft 1\n\nuse lib\n\nfn main(x: f64) -> (y: i64) {\n    y = lib.g(x)\n}\n";
    for (grid, drawn, view_box, used) in [
        ("48 32", (500, 1200, 3000, 2000), "0 0 48 32", "width=\"30\" height=\"20\""),
        ("32", (1000, 1200, 2000, 2000), "0 0 32 32", "width=\"20\" height=\"20\""),
        ("16 32", (1500, 1200, 1000, 2000), "0 0 16 32", "width=\"10\" height=\"20\""),
        ("80 32", (0, 1400, 4000, 1600), "0 0 80 32", "width=\"40\" height=\"16\""),
    ] {
        let g = format!("labcraft 1\n\n{G}\nterminals {{\n    top 4\n    left 3\n}}\n\nicon {grid} {{\n    line (0, 0) (16, 32)\n}}\n");
        let (checked, names) = checked(&[("main.lcf", main), ("lib/g.lcf", &g)]);
        assert!(checked.report.diagnostics().is_empty(), "{grid}: {:?}", checked.report.diagnostics());
        let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
            panic!()
        };
        let shapes: Vec<&Shape> = drawing.groups.iter().flat_map(|group| &group.shapes).collect();
        // The band, 12 high, on top of the block: where the block starts.
        let (x0, y0) = shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Rect { x, y, width: 4000, height: 1200, paint, .. } if paint.fill_token() == Some("band.fill") => Some((*x, *y)),
                _ => None,
            })
            .unwrap();
        let icon = shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Icon { x, y, width, height, .. } => Some((x - x0, y - y0, *width, *height)),
                _ => None,
            })
            .unwrap();
        assert_eq!(icon, drawn, "{grid}");
        let text = svg(&drawing, crate::Theme::Light);
        assert!(text.contains(&format!("viewBox=\"{view_box}\"")), "{grid}");
        assert!(text.contains(used), "{grid}");
    }
}

/// A value too many for a variant, which `check` refuses, is still drawn, by its position, as an argument too many for a
/// function (decided at step 2 of M0v).
#[test]
fn a_value_too_many_for_a_variant_is_drawn() {
    let v = "labcraft 1\n\ntype V = enum { A, B(f64) }\n";
    let main = "labcraft 1\n\nfn main(x: f64, z: f64) -> (v: V) {\n    v = V.B(x, z)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("V.lct", v)]);
    assert!(!checked.report.diagnostics().is_empty());
    let graph = graph(&checked, &names, "main.lcf");
    assert_eq!(graph.nodes[0].inputs.iter().map(|input| input.name.as_str()).collect::<Vec<_>>(), ["0", "1"]);
}

/// Each field of a template is an input of its own, wired or not, named after the field without its format, once, in the
/// order of the template (spec 5.4, #475); a wire or a constant names it `t.b` (commands.md 9.4), and it takes any value.
/// The names written by hand from the templates.
#[test]
fn each_field_of_a_template_is_an_input_wired_or_not() {
    let main = |call: &str| format!("labcraft 1\n\nuse string\n\nfn main(x: f64) -> (t: string) {{\n    t = {call}\n}}\n");
    for (call, fields) in [
        ("string.format(\"{a} {b:.4}\")", ["a", "b"]),
        // Wired, the field keeps the place of the template, not that of its argument.
        ("string.format(\"{a} {b:.4}\", b: x)", ["a", "b"]),
        ("string.format(\"{a} {b:.4}\", b: x, a: 1.5)", ["a", "b"]),
        // A field written twice is one terminal (spec 5.4).
        ("string.format(\"{a} {b:.4} {a:x}\")", ["a", "b"]),
    ] {
        let text = main(call);
        let (checked, names) = checked(&[("main.lcf", &text)]);
        let graph = graph(&checked, &names, "main.lcf");
        let inputs: Vec<&str> = graph.nodes[0].inputs.iter().map(|input| input.name.as_str()).collect();
        assert_eq!(inputs, ["template", fields[0], fields[1]], "{call}");
        let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
            panic!()
        };
        let ports: Vec<_> = drawing.real_ports().iter().filter(|port| port.input && port.name.starts_with("t.")).collect();
        let named: Vec<&str> = ports.iter().map(|port| port.name.as_str()).collect();
        assert_eq!(named, ["t.template", "t.a", "t.b"], "{call}");
        // The template takes no wire; its fields do.
        let never: Vec<bool> = ports.iter().map(|port| port.never.is_empty()).collect();
        assert_eq!(never, [false, true, true], "{call}");
    }
}

/// The fields of a template stop building at the budget of terminals (`LC7002`, cli.md 7.6): a `string.format` of 20 fields
/// and no arguments, under a budget of 10, builds its template and 10 fields, one input more than the room, and its output:
/// 12 terminals, not the 22 of all its fields. Worked out by hand from the room of the node (10, the first node).
#[test]
fn the_fields_of_a_template_stop_at_the_budget_of_terminals() {
    let template: Vec<String> = (0..20).map(|k| format!("{{f{k}}}")).collect();
    let main = format!("labcraft 1\n\nuse string\n\nfn main(x: f64) -> (t: string) {{\n    t = string.format(\"{}\")\n}}\n", template.join(" "));
    let (checked, names) = checked(&[("main.lcf", &main)]);
    let file = &checked.files[index_of(&checked, "main.lcf")];
    let function = function_of(file).unwrap();
    let orders = orders_of(file, function, &names);
    let Err(crate::graph::TooLarge(counts)) = Builder::new(&checked, file, &names).graph(function, &orders, 10) else { panic!("drawn") };
    assert_eq!((counts.nodes, counts.terminals), (1, 12));
    // Room for all of them: 22.
    assert!(Builder::new(&checked, file, &names).graph(function, &orders, 22).is_ok());
    let drawn = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits { max_nodes: 2 });
    assert_eq!(codes(&drawn), [Code::Lc7002]);
}

/// A `string.format` grows down with its fields (N-6, notation 3.2): its file of `libs/string` gives it one place
/// (`left 1`, A.2), and it grows by one place per line, the template and each field, 8 each with 8 more for the edges: 24
/// high for two lines, 40 for four, 48, 56 and 64 for five, six and seven; 40 wide. Its one output never makes a line
/// more. Worked out by hand from notation 3.2, in hundredths.
#[test]
fn a_template_with_more_fields_makes_a_taller_block() {
    let main = |template: &str| format!("labcraft 1\n\nuse string\n\nfn main(x: f64) -> (t: string) {{\n    t = string.format(\"{template}\")\n}}\n");
    let size = |template: &str| {
        let text = main(template);
        let (checked, names) = checked(&[("main.lcf", &text)]);
        let placed = &placed_of(&checked, &names, "main.lcf")["t"];
        (placed.width, placed.height)
    };
    assert_eq!(size("{a}"), (4000, 2400));
    assert_eq!(size("{a} {b} {c}"), (4000, 4000));
    assert_eq!(size("{a} {b} {c} {d}"), (4000, 4800));
    assert_eq!(size("{a} {b} {c} {d} {e}"), (4000, 5600));
    assert_eq!(size("{a} {b} {c} {d} {e} {f}"), (4000, 6400));
}

/// A field is named as every text is cut (architecture: 200 characters), as the name of its argument is: a field of 250
/// characters given by its argument is that argument's terminal, not a field unwired beside an argument too many. No
/// command names it by its cut name (commands.md 9.2), so it takes no wire, given or not.
#[test]
fn a_long_field_is_cut_as_its_argument_is_and_takes_no_wire() {
    let long = "a".repeat(250);
    for (args, wired) in [(format!(", {long}: x"), true), (String::new(), false)] {
        let text = format!("labcraft 1\n\nuse string\n\nfn main(x: f64) -> (t: string) {{\n    t = string.format(\"{{{long}}}\"{args})\n}}\n");
        let (checked, names) = checked(&[("main.lcf", &text)]);
        assert_eq!(checked.report.diagnostics().is_empty(), wired, "{:?}", checked.report.diagnostics());
        let graph = graph(&checked, &names, "main.lcf");
        // The template, then one input, its name 199 characters and `…`, wired from `x` when given.
        let inputs: Vec<(usize, bool)> = graph.nodes[0].inputs.iter().map(|input| (input.name.chars().count(), !input.reads.is_empty())).collect();
        assert_eq!(inputs, [(8, false), (200, wired)]);
        let field = &graph.nodes[0].inputs[1];
        assert!(field.name.ends_with('\u{2026}'));
        assert!(matches!(field.expects, crate::graph::Expects::Never(_)), "{:?}", field.expects);
    }
}

/// The canvas offers what `wire.connect` takes (commands.md 9.4): a template that does not read (R-12) has no field
/// terminal; an argument that no field names takes a wire by its name, as the command gives it, and none by its position
/// (`edit.unknown`). Names written by hand.
#[test]
fn a_template_that_does_not_read_has_no_field_and_an_argument_by_position_takes_no_wire() {
    let main = |call: &str| format!("labcraft 1\n\nuse string\n\nfn main(x: f64) -> (t: string) {{\n    t = {call}\n}}\n");
    for (call, expected) in [
        ("string.format(\"{a} {b c}\")", vec![("t.template", false)]),
        ("string.format(\"{a} {b c}\", a: x)", vec![("t.template", false), ("t.a", true)]),
        ("string.format(\"{a}\", x)", vec![("t.template", false), ("t.a", true), ("t.1", false)]),
        ("string.format(\"{a}\", b: x)", vec![("t.template", false), ("t.a", true), ("t.b", true)]),
        // A field given twice (`LC2102`): the second argument of its name takes no wire.
        ("string.format(\"{a}\", a: x, a: x)", vec![("t.template", false), ("t.a", true), ("t.a", false)]),
        // A template by position after a named argument (`LC2104`), which neither `check` nor the command takes for the
        // template: no field, and that argument by its position, `1`, takes no wire.
        ("string.format(b: x, \"{a} {b}\")", vec![("t.template", false), ("t.b", true), ("t.1", false)]),
    ] {
        let text = main(call);
        let (checked, names) = checked(&[("main.lcf", &text)]);
        let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
            panic!()
        };
        let ports: Vec<(&str, bool)> = drawing
            .real_ports()
            .iter()
            .filter(|port| port.input && port.name.starts_with("t."))
            .map(|port| (port.name.as_str(), port.never.is_empty()))
            .collect();
        assert_eq!(ports, expected, "{call}");
    }
}

// Placement (notation 2.1, and the numbers decided at step 3 of M0v: 24 between stacked nodes, 40 above the axis for a
// column with no node of the chain, a frame at the margin of 16).

fn placed_of(checked: &Checked, names: &Interner, shown: &str) -> std::collections::HashMap<String, crate::Placed> {
    let Drawn::Drawing(drawing) = draw(checked, index_of(checked, shown), names, &ViewState::default(), &DiagramLimits::default()) else { panic!() };
    drawing.placed.into_iter().map(|placed| (placed.key.clone(), placed)).collect()
}

const STEP: &str = "labcraft 1

extern rust(crate: \"labcraft-dev\", function: \"step\")
fn step(v: f64, err: error = none) -> (w: f64, err: error)
";

/// S3 (notation 2.2): `k` skips the columns of `a` and `b` to reach `y`, at the height of its second input. `a`, `b` and
/// `y` are D of 32 (two values in at 8 and 24, the output at 16), each 8 lower than the one before, so that the wire into
/// its first input is straight (#279). `k` leaves its terminal at the height of that input, 24 below the top of `y` and
/// so at the bottom of `b`, which holds it, as it holds the reader; over them is 40 + 16 from there, under them 16: the
/// track runs under them, 16 below the bottom of `b`, and nothing of `k` goes over them. Worked out from the rule, not
/// from a drawing.
#[test]
fn a_track_takes_a_lane_under_the_nodes_when_it_is_nearer() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64, k: f64) -> (y: f64) {\n    a = core.mul(x, x)\n    b = core.mul(a, a)\n    y = core.add(b, k)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let placed = placed_of(&checked, &names, "main.lcf");
    let (a, b, y) = (&placed["a"], &placed["b"], &placed["y"]);
    assert_eq!((a.y, b.y, a.height, b.height), (y.y - 1600, y.y - 800, 3200, 3200));
    let drawing = drawing_of(main);
    let points: Vec<(i64, i64)> = branches(wire_of(&drawing, "k")).into_iter().flatten().copied().collect();
    // The horizontal that passes the columns of `a` and `b`.
    let under = points
        .windows(2)
        .find(|pair| pair[0].1 == pair[1].1 && pair[0].0.min(pair[1].0) < a.x && pair[0].0.max(pair[1].0) > b.x + b.width)
        .map(|pair| pair[0].1);
    assert_eq!(under, Some(b.y + 3200 + 1600));
    assert!(points.iter().all(|&(_, height)| height >= a.y), "{points:?}");
}

/// The heights of a wire's points, each once.
fn heights_of(drawing: &crate::Drawing, value: &str) -> std::collections::BTreeSet<i64> {
    branches(wire_of(drawing, value)).into_iter().flatten().map(|&(_, y)| y).collect()
}

/// #279 (notation 2.1): `a`, a D of 16, its output at 8; `y`, a D of 32, its inputs at 8 and 24. Stacked, both end at the
/// bottom of the frame (no error chain), so the wire `a` leaves at 8 above that bottom and reaches `y` at 24 above it:
/// it bends. Straightened, `y` goes down by 16 so that its first input meets `a` at its height: 16 past the bottom of
/// the body as stacked, within `place.straighten` (48), and the wire has one height. With `place.straighten` at 15, the
/// move is refused whole, and `y` keeps its stacked place, as at 0; at 16, it is kept.
#[test]
fn the_wire_into_the_first_input_is_straightened() {
    let main = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    a = core.neg(x)
    y = core.add(a, x)
}
";
    let drawing = drawing_of(main);
    let (checked, names) = checked(&[("main.lcf", main)]);
    let placed = placed_of(&checked, &names, "main.lcf");
    let (a, y) = (&placed["a"], &placed["y"]);
    assert_eq!((a.height, y.height), (1600, 3200));
    // The output of `a` at 8 from its top, the first input of `y` at 8 from its: one top.
    assert_eq!(y.y, a.y);
    assert_eq!(heights_of(&drawing, "a").len(), 1, "{:?}", heights_of(&drawing, "a"));
    let with = |straighten: i64| {
        let mut style = crate::style::Style::default();
        style.numbers.straighten = straighten;
        crate::style::scope(&std::sync::Arc::new(style), || {
            let placed = placed_of(&checked, &names, "main.lcf");
            (placed["y"].y - placed["a"].y, heights_of(&drawing_of(main), "a").len())
        })
    };
    assert_eq!(with(0), (1600 - 3200, 2));
    assert_eq!(with(1500), (1600 - 3200, 2));
    assert_eq!(with(1600), (0, 1));
}

/// #279 (notation 2.1): of two nodes of a column that want one height, the lower takes it. `p` and `q` both read `a`
/// first; the sweeps stack them, and the lower one, whichever it is, gets the straight wire; the other stays 24 above it.
#[test]
fn of_two_nodes_that_want_one_height_the_lower_takes_it() {
    let main =
        "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (p: f64, q: f64) {\n    a = core.neg(x)\n    p = core.add(a, x)\n    q = core.sub(a, x)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let placed = placed_of(&checked, &names, "main.lcf");
    let (a, p, q) = (&placed["a"], &placed["p"], &placed["q"]);
    let (lower, upper) = if p.y > q.y { (p, q) } else { (q, p) };
    assert_eq!(lower.y, a.y);
    assert_eq!(upper.y, lower.y - 2400 - 3200);
}

/// A node stands in the column after the last node that feeds it; one fed only by the inputs of the function in the
/// first; a node with no input just before its leftmost reader, or in the last column when nothing reads it.
#[test]
fn a_node_stands_after_what_feeds_it() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.neg(x)\n    k = 2.0\n    b = core.mul(a, k)\n    c = core.abs(x)\n    y = core.add(b, c)\n    z = core.neg(c)\n    u = 5.0\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let placed = placed_of(&checked, &names, "main.lcf");
    let columns: Vec<(&str, u32)> = ["a", "k", "b", "c", "y", "z", "u"].iter().map(|key| (*key, placed[*key].column)).collect();
    assert_eq!(columns, [("a", 0), ("k", 0), ("b", 1), ("c", 0), ("y", 2), ("z", 1), ("u", 2)]);
}

/// A node with no input whose reader is in the first column opens a column before it.
#[test]
fn a_constant_before_the_first_column_opens_one() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    m = 3.0\n    y = core.add(m, x)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let placed = placed_of(&checked, &names, "main.lcf");
    assert_eq!((placed["m"].column, placed["y"].column), (0, 1));
}

/// The error chain on one line: its nodes have their error pair on the axis; the others stand above, 24 apart, and a
/// column with no node of the chain starts 40 above the axis.
#[test]
fn the_error_chain_is_one_straight_line() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64, err: error = none) -> (y: f64, err: error) {\n    a, e1 = step(x, err: err)\n    b, e2 = step(a, err: e1)\n    c = core.neg(x)\n    d = core.add(b, c)\n    y, e3 = step(d, err: e2)\n    err = e3\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("step.lcf", STEP)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let placed = placed_of(&checked, &names, "main.lcf");
    let (a, b, y, c, d) = (&placed["a"], &placed["b"], &placed["y"], &placed["c"], &placed["d"]);
    // `step` is a block of 40. Its lines from the top, `x` at 8, and its error pair on the last place, 8 above the bottom:
    // at 32 from its top.
    assert_eq!((a.height, b.y, y.y), (4000, a.y, a.y));
    assert_eq!((a.column, b.column, d.column, y.column), (0, 1, 2, 3));
    let axis = a.y + 3200;
    // `c`, a D of 16 (one value in), in the column of `a`: 24 above it.
    assert_eq!(c.y, a.y - 2400 - 1600);
    // `d` is alone in its column: its bottom 40 above the axis.
    assert_eq!(d.y + 3200, axis - 4000);
}

/// A node that the `layout` section places is there, from the top-left corner of the frame of the function; a node
/// that would cover it moves up out of its way, 24 above it.
#[test]
fn a_placed_node_keeps_its_place() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.neg(x)\n    y = core.abs(x)\n}\n\nlayout {\n    node y at (66, 72)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let placed = placed_of(&checked, &names, "main.lcf");
    let (a, y) = (&placed["a"], &placed["y"]);
    // `a` stands in the first column: after the name `x` (one cell at 10, 6.02), 16 before it and 8 after it, the
    // narrowest channel, 16, its wire being straight, and the half terminal of 3: 49.02 from the corner of the frame,
    // up to its grid of 8, 56 (#327), its block, 16 wide, reaching 72. It reaches over `y`, at 66, so it goes up, 24
    // above it: at 72 - 24 - 16 = 32
    // from the corner, higher than the header of 24 and its margin of 16 (40). The frame grows up by 8 so that it holds
    // it: its top is at the margin, 16, its corner 8 lower, at 24 (notation 5).
    // Across, the margin of 16 is around everything: left of the frame, the `?` of `x`, which has no default, reaches 8 + 3 + 8 and its
    // box, one cell of 10 (6.02) between its two rounded sides of 6: 37.02, 53.02 with the margin, up to the grid of 8: the frame is at 56.
    assert_eq!((y.x, y.y), (5600 + 6600, 2400 + 7200));
    assert_eq!((a.x, a.y), (5600 + 5600, 2400 + 3200));
}

/// Notation 2.1: in a function with no `err` input, a node whose error pair is wired on neither side is on no chain, though it
/// comes first in the order of the lines: the two waits stay on one line, below it. Alone, it is the chain.
#[test]
fn a_clock_off_the_error_wire_does_not_start_the_chain() {
    let source = "labcraft 1\n\nuse time\n\nfn main(d: duration) -> (began: timestamp, err: error) {\n    began, _ = time.now()\n    e1 = time.wait(d)\n    err = time.wait(d, err: e1)\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let placed = placed_of(&checked, &names, "main.lcf");
    assert_eq!(placed["e1"].y, placed["err"].y);
    assert!(placed["began"].y + placed["began"].height <= placed["e1"].y, "above the chain: {placed:?}");
}

/// #316 (notation 2.1, "A partial `layout` section"): a node that the file places over a node of the chain stays where
/// it is, and the column of the node of the chain slides right along the axis, the chain straight.
#[test]
fn a_node_of_the_chain_under_a_placed_node_slides_right() {
    let chain = "labcraft 1\n\nuse core\nuse time\n\n/// Two waits on the error chain, and a value off it.\n\
                 fn main(a: f64, err: error = none) -> (out: f64, err: error) {\n    e1 = time.wait(1 ms, err: err)\n    \
                 e2 = time.wait(2 ms, err: e1)\n    out = core.neg(a)\n    err = e2\n}\n";
    let placed_with = |text: &str, layout: &str| {
        let main = format!("{text}{layout}");
        let (checked, names) = checked(&[("main.lcf", &main)]);
        assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
        placed_of(&checked, &names, "main.lcf")
    };
    let layout = "\nlayout {\n    node out at (240, 90)\n}\n";
    let free = placed_with(chain, "");
    let placed = placed_with(chain, layout);
    let (e1, e2, out) = (&placed["e1"], &placed["e2"], &placed["out"]);
    // `out` where the file puts it, from the corner of the frame: the margin of 16 above it, as nothing rises above the
    // header, and across, what the default of `err` takes: its terminal, 8 outside the edge and 3 for its half, 8 to its box,
    // and the box `none`, 4 cells of 6.02, 4 on each side, a chevron of 6 and 4 before it, 42.08: 61.08, which with the
    // margin of 16 is 77.08, 80 on the grid of 8.
    assert_eq!((out.x, out.y, out.at), (8000 + 24000, 1600 + 9000, Some((24000, 9000))));
    // The chain straight: two blocks of `time.wait`, alike, one top.
    assert_eq!(e1.y, e2.y);
    // `e1`, before `out`, stays where the automatic placement puts it.
    assert_eq!((e1.x, e1.y), (free["e1"].x, free["e1"].y));
    // `e2` reaches 45.08 left of its block: its box `2 ms`, 4 cells of 6.02 at 10 (24.08), 6 in its round end and 4 on its
    // right, ends 8 left of its terminal, which reaches 3 out of the block (notation 2.3, 2.7, 3.2). `out`, a D of 16
    // across, reaches 3 right of its block, by the half of its terminal: 240 + 16 + 3 = 259 from the corner of the frame.
    // With the narrowest channel, 16, the block of `e2` starts at 259 + 16 + 45.08 = 320.08, which the grid of 8 of the
    // frame puts at 328.
    assert_eq!(e2.x, 8000 + 32800);
    // Without the slide, `out` covered `e2`: the automatic placement put its pill under the right half of `out`, the
    // blocks one over the other in height (the 16 of `out` from 90, the 40 of `e2` from the same top as `e1`).
    let reach = |node: &crate::Placed| node.x - 4508;
    assert!(reach(&free["e2"]) < out.x + out.width && free["e2"].y < out.y + out.height && out.y < free["e2"].y + free["e2"].height);
    // Now its pill is clear of `out` by the narrowest channel, at least.
    assert!(reach(e2) >= out.x + out.width + 1600);
    // No two blocks overlap.
    for (one, two) in [(e1, e2), (e1, out), (e2, out)] {
        let apart = one.x + one.width <= two.x || two.x + two.width <= one.x || one.y + one.height <= two.y || two.y + two.height <= one.y;
        assert!(apart, "{} and {} overlap", one.key, two.key);
    }
    // A third wait after `e2`: its column slides by as much as that of `e2`, and the chain stays straight.
    let longer = chain.replace("    err = e2\n", "    e3 = time.wait(3 ms, err: e2)\n    err = e3\n");
    let (free, placed) = (placed_with(&longer, ""), placed_with(&longer, layout));
    let slid = placed["e2"].x - free["e2"].x;
    assert!(slid > 0);
    assert_eq!(placed["e3"].x - free["e3"].x, slid);
    assert_eq!((placed["e1"].x, placed["e2"].y, placed["e3"].y), (free["e1"].x, placed["e1"].y, placed["e1"].y));
}

/// #316 (notation 2.1, "A partial `layout` section"), decision of the owner, 2026-12-10: a node of the chain that the
/// file places pushes nothing, and the node of the chain before it slides no closer to it than the narrowest channel, on
/// the grid, so that the chain never runs backward; a placed node that still covers it then gets `LC7006`.
#[test]
fn a_node_of_the_chain_stops_before_one_that_the_file_places() {
    let chain = "labcraft 1\n\nuse core\nuse time\n\n/// Three waits on the error chain, and a value off it.\n\
                 fn main(a: f64, err: error = none) -> (out: f64, err: error) {\n    e1 = time.wait(1 ms, err: err)\n    \
                 e2 = time.wait(2 ms, err: e1)\n    e3 = time.wait(3 ms, err: e2)\n    out = core.neg(a)\n    err = e3\n}\n";
    let placed_with = |layout: &str| {
        let main = format!("{chain}{layout}");
        let (checked, names) = checked(&[("main.lcf", &main)]);
        assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
        (placed_of(&checked, &names, "main.lcf"), drawing_of(&main).warnings)
    };
    let (free, _) = placed_with("");
    // From the corner of the frame, at (80, 16) as in the test before, in units of the file.
    let (x2, top) = ((free["e2"].x - 8000) / 100, (free["e2"].y - 1600) / 100);
    assert_eq!(((free["e2"].x - 8000) % 100, (free["e2"].y - 1600) % 100), (0, 0));
    let width = free["e2"].width;
    // `out`, a D of 16, over the block of `e2`, 8 into it across and down. `e3` on the axis, where its box `3 ms`
    // (45.08 left of its block, as the `2 ms` of `e2`) leaves `e2` 12 to 13 to slide with the narrowest channel, 16, after
    // its terminal, which reaches 3 out of its block: e2 + width + 3 + 16 + 12 + 45.08, rounded up to a whole unit.
    let e3_at = x2 * 100 + width + 300 + 1600 + 1200 + 4508;
    let e3_at = (e3_at + 99) / 100;
    let layout = format!("\nlayout {{\n    node e3 at ({e3_at}, {top})\n    node out at ({}, {})\n}}\n", x2 + 8, top + 8);
    let (placed, warnings) = placed_with(&layout);
    let (e2, e3) = (&placed["e2"], &placed["e3"]);
    // `e2` would need 8 + 16 + 3 + 16 + 45.08 = 88.08 to clear `out`, 96 on the grid; the wall leaves it 12 to 13, which
    // the grid of 8 makes 8.
    assert_eq!(e2.x, free["e2"].x + 800);
    assert_eq!((e2.y, e3.y, e3.x), (placed["e1"].y, placed["e1"].y, 8000 + e3_at * 100));
    assert!(e2.x + e2.width + 300 + 1600 <= e3.x - 4508);
    // `out` still covers its block: one `LC7006`, at the entry of `out`, line 17 (1 `labcraft`, 3 and 4 `use`, 6 the
    // comment, 7 `fn`, 13 its `}`, 15 `layout {`, 16 `node e3`, 17 `node out`).
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    assert_eq!(warnings[0].code(), labcraft_types::Code::Lc7006);
    assert!(warnings[0].message.starts_with("node `out` covers node `e2`"), "{}", warnings[0].message);
    assert_eq!(warnings[0].span.map(|span| span.start.line), Some(17));
    // With room to clear `out`, the same `e2` slides past it and nothing is said.
    let far = format!("\nlayout {{\n    node e3 at ({}, {top})\n    node out at ({}, {})\n}}\n", e3_at + 120, x2 + 8, top + 8);
    let (placed, warnings) = placed_with(&far);
    assert_eq!(placed["e2"].x, free["e2"].x + 9600);
    assert!(warnings.is_empty(), "{warnings:?}");
}

/// The terminals of a frame, from the top: each where it prefers, 24 below the one before, the pinned one on the axis.
#[test]
fn the_terminals_of_a_frame_keep_their_order() {
    let heights = crate::place::resolve(&[Some(-5000), Some(-4900), None, Some(0)], &[false, false, false, true], &[None; 4], &[]);
    // Down: -5000, then -4900 is pushed to -2600, the third goes 24 after it to -200, the last stays on the axis. Up:
    // -200 rises to -2400, -2600 to -4800, -5000 to -7200.
    assert_eq!(heights, [-7200, -4800, -2400, 0]);
}

/// The outputs of a structure that its bodies do not give (`LC2103`) keep 8 from the terminals of its edge and from each
/// other: up from the middle, then down from it once the top is passed, then on up (notation 2.2). Worked by hand, 800
/// apart.
#[test]
fn the_outputs_a_structure_does_not_give_keep_8_apart() {
    let edge = crate::place::edge_outputs;
    // The finding of the fuzz: one terminal 400 below the middle; the second output goes 800 above it.
    assert_eq!(edge(2, 1, &[13600], 13200, (0, 20000)), [13600, 12800]);
    // An `until` at 13600 is no output: the outputs not given pass the register's terminal at 11200 and keep 800 apart.
    assert_eq!(edge(3, 1, &[11200, 13600], 11200, (0, 20000)), [11200, 10400, 9600]);
    // Exactly 800 from a terminal is free.
    assert_eq!(edge(1, 0, &[12000], 12800, (0, 20000)), [12800]);
    // Up to the top, 0; then down from the middle, past the terminal at 1600, to 4000; then on up.
    assert_eq!(edge(6, 0, &[1600], 1600, (0, 4000)), [800, 0, 2400, 3200, 4000, -800]);
}

/// The same file gives the same placement, whatever the order in which names were interned.
#[test]
fn placement_does_not_depend_on_the_interner() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64, err: error = none) -> (y: f64, err: error) {\n    a, e1 = step(x, err: err)\n    b, e2 = step(a, err: e1)\n    c = core.neg(x)\n    d = core.add(b, c)\n    y, e3 = step(d, err: e2)\n    err = e3\n}\n";
    let files = [("main.lcf", main), ("step.lcf", STEP)];
    let (checked, names) = checked(&files);
    let mut other = Interner::new();
    for name in ["zz", "e3", "d", "c", "b", "a", "y", "x"] {
        other.intern(name);
    }
    let checked_other = checked_with(&files, &mut other);
    let one = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default());
    let two = draw(&checked_other, index_of(&checked_other, "main.lcf"), &other, &ViewState::default(), &DiagramLimits::default());
    assert_eq!(one, two);
}

/// The chain goes through a loop on one straight line: the error register of the loop is on the axis, and the chain
/// inside goes on along it (notation 2.1, 5.1).
#[test]
fn the_chain_goes_straight_through_a_loop() {
    let main = "labcraft 1\n\nfn main(x: f64, err: error = none) -> (y: f64, err: error) {\n    a, e1 = step(x, err: err)\n    w, e3 = loop\n        carry v = a,\n        carry e = e1\n    {\n        b, e2 = step(v, err: e)\n        next v = b\n        next e = e2\n        until true\n    }\n    y, e4 = step(w, err: e3)\n    err = e4\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("step.lcf", STEP)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let placed = placed_of(&checked, &names, "main.lcf");
    // Three blocks of `step`, 48 high, their error pair 40 from their top: one line, one top.
    assert_eq!((placed["w/b"].y, placed["y"].y), (placed["a"].y, placed["a"].y));
}

/// The columns on the grid of 8 of their frame, counted from its origin (notation 2.2, #327). Worked out by hand: `a`, a D
/// of 16 × 16 for one value in (notation 3.2) whose terminals reach 3 out of it, stands after the name `x` (one cell at
/// 10, 6.02), 16 before it and 8 after it, the narrowest channel, 16, its wires being straight, and its half terminal of
/// 3: at 49.02, which goes to 56. `b` stands 3 + 16 + 3 after the right edge of `a`, at 56 + 16 + 22 = 94, which goes to
/// 96; `y` at 96 + 38 = 134, so 136. Without the grid they would stand at 49.02, 87.02 and 125.02.
#[test]
fn the_columns_are_on_the_grid_of_their_frame() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.neg(x)\n    b = core.neg(a)\n    y = core.neg(b)\n}\n";
    let drawing = drawing_of(main);
    let across = |key: &str| drawing.in_frame(drawing.placed.iter().position(|placed| placed.key == key).unwrap()).unwrap().0;
    assert_eq!((across("a"), across("b"), across("y")), (5600, 9600, 13600));
}

/// One grid of 8 per frame (notation 2.2, #327): the main chain of a body on the grid of its frame, counted from its
/// origin, and so every terminal of every node. Worked out by hand: `step` is a block of 40, `v` on its first place, 8
/// below its top, its error pair on the last one, 32 below it. From the axis, the block stands at -32, `x` and `y` at
/// the height of `v` and `w`, -24, the error terminals on the axis. What is highest is the terminal `x`, 12 above its
/// height (half the 24 between two terminals): -36. Under the header of 24 and the margin of 16, the axis would be 40 +
/// 36 = 76 below the origin, 4 off the grid: it goes to 80.
#[test]
fn the_main_chain_is_on_the_grid_of_its_frame() {
    let main = "labcraft 1\n\nfn main(x: f64, err: error = none) -> (y: f64, err: error) {\n    y, e1 = step(x, err: err)\n    err = e1\n}\n";
    let drawing = drawing_with(&[("main.lcf", main), ("step.lcf", STEP)]);
    let frame = &drawing.bodies[0];
    assert_eq!(frame.axis.map(|axis| axis - frame.origin.1), Some(8000));
    let step = drawing.placed.iter().find(|placed| placed.key == "y").unwrap();
    assert_eq!(step.y - frame.origin.1, 8000 - 3200);
    // The same in the frame of a loop, inner frames too: each port of a node or of a structure, where its wire meets
    // it, is a whole number of 8 below the origin of the frame where that wire lies.
    let looped = "labcraft 1\n\nfn main(x: f64, err: error = none) -> (y: f64, err: error) {\n    a, e1 = step(x, err: err)\n    w, e3 = loop\n        carry v = a,\n        carry e = e1\n    {\n        b, e2 = step(v, err: e)\n        next v = b\n        next e = e2\n        until true\n    }\n    y, e4 = step(w, err: e3)\n    err = e4\n}\n";
    for drawing in [drawing, drawing_with(&[("main.lcf", looped), ("step.lcf", STEP)])] {
        assert!(drawing.bodies.iter().all(|body| body.axis.is_none_or(|axis| (axis - body.origin.1) % 800 == 0)));
        // Across too: every node, a structure included, at a whole number of 8 from the origin of its frame.
        for (at, placed) in drawing.placed.iter().enumerate() {
            let (x, _) = drawing.in_frame(at).unwrap();
            assert_eq!(x.rem_euclid(800), 0, "{} at {x}", placed.key);
        }
        for port in drawing.ports.iter().filter(|port| port.placed.is_some()) {
            let origin = drawing.bodies[port.body].origin.1;
            assert_eq!((port.y - origin).rem_euclid(800), 0, "{} at {} in body {}", port.name, port.y - origin, port.body);
        }
    }
}

/// The last arm of a `match` is on the axis: the error enters and leaves the `match` on that line, even when only an
/// arm above reads it, so that the chain around stays straight (notation 5.2).
#[test]
fn the_chain_goes_straight_through_a_match() {
    let main = "labcraft 1\n\nfn main(x: f64, c: i32, err: error = none) -> (z: f64, err: error) {\n    a, e0 = step(x, err: err)\n    y, e = match c {\n        1 => {\n            v, e1 = step(a, err: e0)\n            yield (v, e1)\n        }\n        _ => yield (a, none)\n    }\n    z, e9 = step(y, err: e)\n    err = e9\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("step.lcf", STEP)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let placed = placed_of(&checked, &names, "main.lcf");
    assert_eq!(placed["z"].y, placed["a"].y);
}

/// Two arms can each have a line of one name: the arm is part of what follows a node (notation 2.1).
#[test]
fn a_node_is_followed_by_its_arm() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64, c: i32) -> (y: f64) {\n    y = match c {\n        1 => {\n            v = core.neg(x)\n            yield v\n        }\n        _ => {\n            v = core.abs(x)\n            yield v\n        }\n    }\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let placed = placed_of(&checked, &names, "main.lcf");
    assert!(placed.contains_key("y:1/v") && placed.contains_key("y:2/v"), "{:?}", placed.keys().collect::<Vec<_>>());
}

/// The selector of a `handle` stands at the level of its header, as that of a `match` does, unfolded and in tabs: an outer
/// error that an arm reads, on the bottom line, has a point of its own (notation 5.2; decision of the owner, 2026-12-20,
/// #741). Until then both were at one point in tabs.
#[test]
fn the_selector_of_a_handle_stands_at_its_header() {
    let text = "labcraft 1\n\nuse time\n\nfn main(a: error, e: error) -> (err: error) {\n    err = loop carry e = e {\n        e1 = time.wait(1 ms, err: a)\n        e2 = handle e1 {\n            ok => {\n                e3 = time.wait(1 ms, err: e)\n                yield e3\n            }\n            _(other) => yield other\n        }\n        next e = e2\n        until true\n    }\n}\n";
    for tabs in [false, true] {
        let (checked, names) = checked(&[("main.lcf", text)]);
        assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
        let view = ViewState { tabs, ..ViewState::default() };
        let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &view, &DiagramLimits::default()) else {
            panic!("not drawn")
        };
        let handle = drawing.placed.iter().position(|node| node.name == "e2").unwrap();
        let left = |caption: &str| {
            let of = |port: &&crate::Port| port.placed == Some(handle) && port.input && !port.frame && port.caption == caption;
            drawing.ports.iter().find(of).unwrap_or_else(|| panic!("no input {caption}")).y
        };
        let top = drawing.placed[handle].y;
        assert_eq!(left("e1"), top + crate::style::frame_header() / 2, "tabs {tabs}: the middle of the header");
        assert!(left("e") > top + crate::style::frame_header(), "tabs {tabs}: {} under the header of {top}", left("e"));
    }
}

/// On the error chain, the wire rises to the header of a `handle`, whose output is on the axis: the chain goes on there, and
/// the frame stands above it as that of a `match` does (notation 2.1, "Through structures").
#[test]
fn the_output_of_a_handle_is_on_the_axis() {
    let text = "labcraft 1\n\nuse time\n\nfn main(err: error) -> (err: error) {\n    e1 = time.wait(1 ms, err: err)\n    e2 = handle e1 {\n        ok => yield none\n        _(other) => yield other\n    }\n    err = time.wait(1 ms, err: e2)\n}\n";
    for tabs in [false, true] {
        let (checked, names) = checked(&[("main.lcf", text)]);
        let view = ViewState { tabs, ..ViewState::default() };
        let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &view, &DiagramLimits::default()) else {
            panic!("not drawn")
        };
        let out = |name: &str| {
            let node = drawing.placed.iter().position(|node| node.name == name).unwrap();
            drawing.ports.iter().find(|port| port.placed == Some(node) && !port.input && !port.frame && port.name == name).unwrap().y
        };
        assert_eq!(out("e2"), out("e1"), "tabs {tabs}");
    }
}

/// The wire to the header of a `handle` goes along the axis past the columns that the chain skips, then up in the channel
/// before the `handle`: never below the axis (notation 2.1, "Through structures").
#[test]
fn the_error_goes_along_the_axis_to_the_handle() {
    let text = "labcraft 1\n\nuse core\nuse time\n\nfn main(d: f64, err: error) -> (y: f64, err: error) {\n    a = core.add(d, 1.0)\n    b = core.mul(a, 2.0)\n    c = core.mul(b, 3.0)\n    e1 = time.wait(1 ms, err: err)\n    y, err = handle e1 {\n        ok => yield (c, none)\n        _(other) => yield (0.0, other)\n    }\n}\n";
    let (checked, names) = checked(&[("main.lcf", text)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!("not drawn")
    };
    let points = points_of(&drawing, "e1");
    let out = drawing.ports.iter().find(|port| !port.input && port.name == "e1").unwrap().y;
    assert_eq!(points.iter().map(|&(_, y)| y).max(), Some(out), "{points:?}");
    let rises = points.windows(2).filter(|pair| pair[0].0 == pair[1].0).count();
    assert_eq!(rises, 1, "{points:?}");
    // A node that the file places on the way, its bottom edge at the height of the axis: the wire goes 16 below it.
    let (b, (fx, fy, ..)) = (placed_named(&drawing, "b"), drawing.bodies[0].frame);
    let at = ((b.x - fx) / 100, (out - b.height - fy) / 100);
    let near = drawing_of(&format!("{text}\nlayout {{\n    node b at ({}, {})\n}}\n", at.0, at.1));
    let b = placed_named(&near, "b");
    let out = near.ports.iter().find(|port| !port.input && port.name == "e1").unwrap().y;
    assert_eq!(b.y + b.height, out);
    assert!(points_of(&near, "e1").iter().any(|&(_, y)| y >= out + 1600), "{:?}", points_of(&near, "e1"));
}

/// The loop of #684: `wait`, the only node of its chain, placed above the axis, and `w` placed just above the axis, on the
/// way of the error from `e` to `wait`.
const LOOP_684: &str = "labcraft 1

use core
use time

fn main(a: f64, b: f64, err: error = none) -> (y: f64, z: f64, err: error) {
    x = core.abs(b)
    y, e = loop carry v = a, carry e = err {
        w = core.neg(v)
        done = core.gt(w, 0.0)
        #wait: next e = time.wait(1 ms, err: e)
        next v = w
        until done
    }
    z = core.neg(x)
    err = e
}

layout {
    node #wait at (112, 96)
    node w at (40, 144)
}
";

/// #684: in a body where the file places a node, an error that leaves an axis on which no node stands goes to its reader
/// as a value does, above the axis (notation 2.2, decision of the owner, 2026-12-21): `w`, placed just above the axis, no
/// longer sends the wire from `e` to `wait` 16 below it. With `wait` placed below the axis, the wire goes down to it
/// without rising over `w`. While a node stands on the axis, the error still goes below
/// (`the_error_goes_along_the_axis_to_the_handle`).
#[test]
fn an_error_leaves_an_empty_axis_above_it() {
    let route = |text: &str| {
        let drawing = drawing_of(text);
        let body = placed_named(&drawing, "y").holds[0];
        let axis = drawing.bodies[body].axis.unwrap();
        let w = placed_named(&drawing, "w");
        assert!(w.y + w.height < axis && w.y + w.height + 1600 > axis, "`w` just above the axis: {} {axis}", w.y + w.height);
        let points: Vec<(i64, i64)> = points_of(&drawing, "e").into_iter().filter(|&point| in_body(&drawing, body, point)).collect();
        (axis, points)
    };
    let (axis, points) = route(LOOP_684);
    assert!(points.iter().all(|&(_, y)| y <= axis), "{points:?} below {axis}");
    let (axis, points) = route(&LOOP_684.replace("node #wait at (112, 96)", "node #wait at (112, 240)"));
    assert!(points.iter().all(|&(_, y)| y >= axis), "{points:?} above {axis}");
}

/// A function whose values `p` and `r` the file places below the axis, `q` above it between them: the wire from `p` to
/// `r` passes over the column of `q`. Without a position for `err`, the node of the chain stands between them.
const BELOW_THE_AXIS: &str = "labcraft 1

use core
use time

fn main(a: f64, err: error = none) -> (y: f64, err: error) {
    p = core.neg(a)
    q = core.abs(p)
    r = core.neg(p)
    y = core.add(q, r)
    err = time.wait(1 ms, err: err)
}

layout {
    node p at (40, 176)
    node q at (120, 40)
    node r at (200, 176)
    node y at (280, 40)
";

/// In a body where the file places a node, the axis bounds a wire only over the columns where a node stands on it
/// (notation 2.2, decision of the owner, 2026-12-21). The node of the chain placed right of `r`, the wire
/// from `p` to `r`, both below the axis, runs below it, straight, instead of over the axis and back, across the chain
/// twice; where the node of the chain stands between them, it still goes over the axis.
#[test]
fn a_wire_below_the_axis_stays_there_where_no_node_stands_on_it() {
    let route = |layout: &str| {
        let drawing = drawing_of(&format!("{BELOW_THE_AXIS}{layout}}}\n"));
        (drawing.bodies[0].axis.unwrap(), reader_paths(&drawing, "p").into_iter().nth(1).unwrap())
    };
    let (axis, path) = route("    node err at (360, 120)\n");
    assert!(path.iter().all(|&(_, y)| y == path[0].1 && y > axis), "{path:?}, the axis at {axis}");
    let (axis, path) = route("");
    assert!(path.iter().any(|&(_, y)| y < axis), "{path:?}, the axis at {axis}");
}

/// A node that the file places in an arm, above its header, raises the header and moves no other node that the file places
/// (notation 2.1, "A partial `layout` section"): `f` keeps its distance to the axis, beside a `match` and a `handle`.
#[test]
fn a_header_raised_by_an_arm_moves_no_placed_node() {
    let shapes = [
        ("handle a {\n            ok => {", "error", "_(other) => yield other"),
        ("match a {\n            true => {", "bool", "_ => yield none"),
        // Fed by a node of the loop, whose wire the straightening and the tracks follow.
        ("handle f {\n            ok => {", "error", "_(other) => yield other"),
    ];
    for (head, family, last) in shapes {
        let to_axis = |at: i64| {
            let text = format!(
                "labcraft 1\n\nuse core\nuse errors\nuse time\n\nfn main(a: {family}, err: error) -> (err: error) {{\n    err = loop carry e = err {{\n        e1 = time.wait(1 ms, err: e)\n        f = time.wait(3 ms)\n        k = {head}\n                n = time.wait(2 ms)\n                yield n\n            }}\n            {last}\n        }}\n        e2 = errors.merge(e1, k)\n        e9 = errors.merge(e2, f)\n        next e = e9\n        until true\n    }}\n}}\n\nlayout {{\n    node f at (40, 64)\n    node n at (64, {at})\n}}\n"
            );
            let (checked, names) = checked(&[("main.lcf", &text)]);
            assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
            let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default())
            else {
                panic!("not drawn")
            };
            placed_named(&drawing, "e1").y - placed_named(&drawing, "f").y
        };
        assert_eq!(to_axis(40), to_axis(-400), "{head}");
    }
}

/// A value that is also the selector enters by the selector, which serves as its notch: one wire outside (notation 5).
#[test]
fn the_selector_is_the_notch_of_its_value() {
    let main = "labcraft 1\n\nfn main(c: i32) -> (y: i32) {\n    y = match c {\n        1 => yield c\n        _ => yield 0\n    }\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let graph = graph(&checked, &names, "main.lcf");
    assert_eq!(graph.nodes[0].inputs.len(), 1);
    // Outside, one wire: from the input `c` of the function to the selector.
    assert_eq!(graph.bodies[0].wires.len(), 2, "{:?}", graph.bodies[0].wires);
}

/// `LC7002` counts the notches: an input of the structure for each outer value, and a notch in each arm that reads it.
#[test]
fn the_notches_are_terminals() {
    let main = "labcraft 1\n\nfn main(a: f64, b: f64, c: i32) -> (y: f64) {\n    y = match c {\n        1 => yield a\n        2 => yield b\n        _ => yield a\n    }\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let file = &checked.files[index_of(&checked, "main.lcf")];
    let function = function_of(file).unwrap();
    let orders = orders_of(file, function, &names);
    // The `match`: its selector and its output, 2; `a` and `b` enter it, 2 inputs; `a` has a notch in two arms, `b` in
    // one, 3: 7 in all.
    assert!(Builder::new(&checked, file, &names).graph(function, &orders, 6).is_err());
    assert!(Builder::new(&checked, file, &names).graph(function, &orders, 7).is_ok());
}

/// The drawing of `main.lcf`, which must check without a diagnostic.
fn drawing_of(main: &str) -> crate::Drawing {
    drawing_with(&[("main.lcf", main)])
}

/// The drawing of `main.lcf` among `files`, which must check without a diagnostic.
fn drawing_with(files: &[(&str, &str)]) -> crate::Drawing {
    drawing_that_says(files, &[])
}

/// The drawing of `main.lcf` among `files`, whose diagnostics have each a code of `codes`.
fn drawing_that_says(files: &[(&str, &str)], codes: &[&str]) -> crate::Drawing {
    drawing_seen(files, codes, &ViewState::default())
}

/// [`drawing_that_says`], as `view` asks.
fn drawing_seen(files: &[(&str, &str)], codes: &[&str], view: &ViewState) -> crate::Drawing {
    let (checked, names) = checked(files);
    assert!(checked.report.diagnostics().iter().all(|found| codes.contains(&found.code().as_str())), "{:?}", checked.report.diagnostics());
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, view, &DiagramLimits::default()) else { panic!() };
    drawing
}

/// What a preview draws is what the drawing after the drop draws, when the drop moves no node and adds no group (checked). Every shape, in any
/// order; of a wire with readers its routes alone, since one that follows shows no pill and no name.
fn drawn_as_after_the_drop(before: &crate::Drawing, after: &crate::Drawing, preview: &[(usize, Vec<Shape>)], what: &str) {
    let places = |drawing: &crate::Drawing| drawing.placed.iter().map(|placed| (placed.x, placed.y, placed.width, placed.height)).collect::<Vec<_>>();
    assert_eq!(places(before), places(after), "the drop moved a node: {what}");
    assert_eq!(before.groups.len(), after.groups.len(), "{what}");
    for (index, (was, now)) in before.groups.iter().zip(&after.groups).enumerate() {
        let previewed = preview.iter().find(|(group, _)| *group == index).map_or(&was.shapes, |(_, shapes)| shapes);
        let only_routes = was.wire.as_ref().is_some_and(|wire| wire.open.is_none());
        let compared = |shapes: &[Shape]| {
            let kept = |shape: &&Shape| !only_routes || matches!(shape, Shape::Wire { .. } | Shape::Circle { radius: 300, .. });
            let mut shapes: Vec<String> = shapes.iter().filter(kept).map(|shape| format!("{shape:?}")).collect();
            shapes.sort();
            shapes
        };
        let (mut shown, mut dropped) = (compared(previewed), compared(&now.shapes));
        assert_eq!(shown.len(), dropped.len(), "group {index}: {what}");
        // Only what differs is said.
        let all_shown = shown.clone();
        shown.retain(|shape| !dropped.contains(shape));
        dropped.retain(|shape| !all_shown.contains(shape));
        let of = was.wire.as_ref().map_or("the frame", |wire| wire.value.as_str());
        assert_eq!(shown, dropped, "{of}, group {index}: {what}");
    }
}

/// The wire of a value: its group.
fn wire_of<'a>(drawing: &'a crate::Drawing, value: &str) -> &'a crate::Group {
    drawing.groups.iter().find(|group| group.wire.as_ref().is_some_and(|wire| wire.value == value)).unwrap()
}

/// The wire that reaches the terminal `input`, as the reports write it (`y.a`, `fn.y`: cli.md 4.3); none when none does.
fn wire_into<'a>(drawing: &'a crate::Drawing, input: &str) -> Option<&'a crate::WireOf> {
    drawing.groups.iter().filter_map(|group| group.wire.as_ref()).find(|wire| wire.to.iter().any(|to| to == input))
}

fn branches(group: &crate::Group) -> Vec<&Vec<(i64, i64)>> {
    group
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Wire { points, .. } => Some(points),
            _ => None,
        })
        .collect()
}

/// An array of wires is a node with an input per element, each reached by its wire, as `ir` lowers it (decision of the
/// owner, M0v step 4); an array of constants stays a constant.
#[test]
fn an_array_of_wires_is_a_node_with_an_input_per_element() {
    let main = "labcraft 1\n\nfn main(a: f64, b: f64) -> (y: [f64], z: [f64]) {\n    y = [a, b]\n    z = [1.0, 2.0]\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let kinds: Vec<(&str, usize)> = graph
        .nodes
        .iter()
        .map(|node| match &node.kind {
            Kind::Construction { ty, .. } => (ty.as_str(), node.inputs.len()),
            Kind::Constant { .. } => ("constant", node.inputs.len()),
            _ => ("other", node.inputs.len()),
        })
        .collect();
    assert_eq!(kinds, [("[ ]", 2), ("constant", 0)]);
    let into: Vec<&str> = graph.bodies[0]
        .wires
        .iter()
        .filter(|wire| matches!(wire.to, crate::graph::End::Node { node: 0, .. }))
        .map(|wire| wire.name.as_str())
        .collect();
    assert_eq!(into, ["a", "b"]);
}

/// A wire into a node carries the conversion that `check` puts on what it reads, in a pill (notation 4.2), and its line
/// keeps its distance as a line with a constant does. A change of scale shows the unit it arrives in; a widening that
/// keeps the value, the arrow alone; the whole conversion goes to the tooltip of the input.
#[test]
fn a_conversion_is_a_pill_on_its_wire() {
    let f0 = "labcraft 1\n\nfn f0(v: f64[V]) -> (w: f64[V]) {\n    w = v\n}\n";
    let main = "labcraft 1\n\nfn main(x: f64[mV]) -> (y: f64[V]) {\n    y = f0(x)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("f0.lcf", f0)]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let pills: Vec<(&str, Option<&str>)> = graph.pills.values().map(|pill| (pill.text.as_str(), pill.conversion.as_deref())).collect();
    assert_eq!(pills, [("\u{2192}V", Some("f64[mV]\u{2192}f64[V]"))]);
    assert_eq!(graph.nodes[0].inputs[0].seldom().pills, ["\u{2192}V"]);
    // `f32` into `f64`: the value is kept.
    let f1 = "labcraft 1\n\nfn f1(v: f64) -> (w: f64) {\n    w = v\n}\n";
    let main = "labcraft 1\n\nfn main(x: f32) -> (y: f64) {\n    y = f1(x)\n}\n";
    let (widened, names) = self::checked(&[("main.lcf", main), ("f1.lcf", f1)]);
    assert!(widened.report.diagnostics().is_empty(), "{:?}", widened.report.diagnostics());
    let built = self::graph(&widened, &names, "main.lcf");
    let pills: Vec<(&str, Option<&str>)> = built.pills.values().map(|pill| (pill.text.as_str(), pill.conversion.as_deref())).collect();
    assert_eq!(pills, [("\u{2192}", Some("f32\u{2192}f64"))]);
}

/// A value read by two nodes is one wire: a trunk, a junction point where a branch leaves it, the terminals it joins in
/// its attributes (cli.md 7.2).
#[test]
fn a_value_read_twice_is_one_wire_with_a_junction() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (a: f64, b: f64) {\n    a = core.neg(x)\n    b = core.abs(x)\n}\n";
    let drawing = drawing_of(main);
    let group = wire_of(&drawing, "x");
    let wire = group.wire.as_ref().unwrap();
    assert_eq!((wire.from.as_deref(), wire.to.len()), (Some("fn.x"), 2));
    assert_eq!(branches(group).len(), 2);
    assert_eq!(group.shapes.iter().filter(|shape| matches!(shape, Shape::Circle { .. })).count(), 1);
    // The first branch starts past the name of the input; the second is drawn from where it leaves the first, a
    // junction point, so that the trunk is drawn once.
    let found = branches(group);
    let junction = group.shapes.iter().find_map(|shape| match shape {
        Shape::Circle { x, y, .. } => Some((*x, *y)),
        _ => None,
    });
    assert_eq!(Some(found[1][0]), junction);
    let svg = crate::svg(&drawing, crate::Theme::Light);
    assert!(svg.contains("<g data-wire=\"x\" data-from=\"fn.x\" data-to=\""), "{svg}");
}

/// R-2: an output of the function can be read back. Bound by a second name (`n = x`), it gives each of its readers, a second
/// output too, the wire of `x`, as a second name that is no output does.
#[test]
fn an_output_bound_by_a_second_name_is_wired_to_what_reads_it() {
    for (signature, body, input, expected) in [
        ("(x: f64) -> (z: f64)", "    n = x\n    z = core.add(n, 1.0)\n", "z.a", "fn.x"),
        ("(x: f64) -> (n: f64, z: f64)", "    n = x\n    z = core.add(n, 1.0)\n", "z.a", "fn.x"),
        ("() -> (n: f64, z: f64)", "    k = 1.5\n    n = k\n    z = core.add(n, 1.0)\n", "z.a", "k.value"),
        ("(x: f64) -> (n: f64, m: f64)", "    n = x\n    m = n\n", "fn.m", "fn.x"),
        ("(x: f64) -> (n: f64, m: f64, z: f64)", "    n = x\n    m = n\n    z = core.add(m, 1.0)\n", "z.a", "fn.x"),
    ] {
        let drawing = drawing_of(&format!("labcraft 1\n\nuse core\n\nfn main{signature} {{\n{body}}}\n"));
        let start = wire_into(&drawing, input).and_then(|wire| wire.from.as_deref());
        assert_eq!(start, Some(expected), "{input} of {signature}\n{body}");
    }
}

/// `Port::group`: an input that a wire reaches has the group that draws that wire, by whatever name it reads the value: an
/// output of the function, a second output, a local second name beside its source (`y` reads `x` itself), in a structure too.
#[test]
fn an_input_that_reads_a_second_name_has_the_group_of_its_wire() {
    let of_an_output = "    n = x\n    z = core.add(n, 1.0)\n";
    let beside_its_source = "    m = x\n    y = core.abs(x)\n    z = core.add(m, 1.0)\n";
    let in_a_loop = "    n = x\n    z = loop carry s = 0.0 {\n        m = n\n        t = core.add(n, m)\n        next s = t\n        \
                     until true\n    }\n";
    for (outputs, body, name, terminal) in [
        ("n: f64, z: f64", of_an_output, "z.a", "z.a"),
        ("n: f64, m: f64", "    n = x\n    m = n\n", "output m", "fn.m"),
        ("y: f64, z: f64", beside_its_source, "z.a", "z.a"),
        ("n: f64, z: f64", in_a_loop, "t.b", "t.b"),
    ] {
        let drawing = drawing_of(&format!("labcraft 1\n\nuse core\n\nfn main(x: f64) -> ({outputs}) {{\n{body}}}\n"));
        let port = drawing.ports.iter().find(|port| port.input && port.name == name).unwrap();
        let group = port.group.and_then(|group| drawing.groups.get(group)).and_then(|group| group.wire.as_ref());
        assert!(group.is_some_and(|wire| wire.to.iter().any(|to| to == terminal)), "{name} of\n{body}{group:?}");
    }
}

/// `Port::group`: a terminal where a wire starts has the group of what reads its value there, by whatever name: an input of the
/// function, an output of a node, a carry. The notch of an outer value has that of the value outside.
#[test]
fn a_terminal_where_a_wire_starts_has_the_group_of_its_readers() {
    let in_a_loop = "    m = x\n    z = loop carry c = 0.0 {\n        k = c\n        t = core.add(k, m)\n        next c = t\n        \
                     until true\n    }\n";
    for (body, value, notch, reader) in [
        ("    z = core.add(x, 1.0)\n", "x", false, "z.a"),
        ("    m = x\n    z = core.add(m, 1.0)\n", "x", false, "z.a"),
        ("    a = core.abs(x)\n    k = a\n    m = k\n    z = core.add(m, 1.0)\n", "a", false, "z.a"),
        (in_a_loop, "x", false, "z.x"),
        (in_a_loop, "x", true, "z.x"),
        (in_a_loop, "c", false, "t.a"),
    ] {
        let drawing = drawing_of(&format!("labcraft 1\n\nuse core\n\nfn main(x: f64) -> (z: f64) {{\n{body}}}\n"));
        let port = drawing.ports.iter().find(|port| !port.input && port.value == value && port.notch == notch).unwrap();
        let group = port.group.and_then(|group| drawing.groups.get(group)).and_then(|group| group.wire.as_ref());
        assert!(group.is_some_and(|wire| wire.to.iter().any(|to| to == reader)), "{value} of\n{body}{group:?}");
    }
}

/// `Port::body`: the body of a notch is the one that binds the name that the notch shows, what the line of a second name reads, and
/// `Port::group` is the wire of that value there (a notch that shows a field has none). Of the notch of the inner `for`, by hand from
/// spec R-3 and R-4: its text, and the structure that holds its body, none for the function.
#[test]
fn a_notch_has_the_body_and_the_wire_of_the_name_that_it_shows() {
    let rows = [
        ("", "i", "", "a", "i", ("a", None)),
        ("    m = a\n", "i", "", "m", "i", ("a", None)),
        ("", "i", "        k = a\n", "k", "i", ("a", None)),
        ("    m = a\n", "i", "        n = m\n", "n", "i", ("m", None)),
        ("", "i", "        k = i\n", "k", "i", ("i", Some("y"))),
        // The outer `for` has a notch of the text `a` too, that of `m`, and binds `a` by a line, by its clause, by a node.
        ("    m = a\n", "i", "        a = i\n        k = a\n", "k", "m", ("a", Some("y"))),
        ("    m = a\n", "a", "        k = a\n", "k", "m", ("a", Some("y"))),
        ("    m = a\n", "i", "        a = core.abs(i)\n        k = a\n", "k", "m", ("a", Some("y"))),
    ];
    let mut wrong = Vec::new();
    for (outside, bound, inside, read, beside, expected) in rows {
        let main = format!(
            "labcraft 1\n\nuse core\n\nfn main(a: f64, xs: [f64]) -> (y: [f64]) {{\n{outside}    y = for {bound} in xs {{\n{inside}        ts = for j in xs {{\n            t = core.add(j, {read})\n            collect t\n        }}\n        u = core.neg({beside})\n        collect u\n    }}\n}}\n"
        );
        let drawing = drawing_of(&main);
        let inner = drawing.placed.iter().position(|placed| placed.name == "ts").unwrap();
        let notches: Vec<&crate::Port> = drawing.ports.iter().filter(|port| port.notch && port.placed == Some(inner)).collect();
        let holder = |port: &crate::Port| drawing.bodies[port.body].owner.map(|owner| drawing.placed[owner].name.as_str());
        let found: Vec<(&str, Option<&str>)> = notches.iter().map(|port| (port.caption.as_str(), holder(port))).collect();
        let wire_in = |port: &crate::Port| Some(drawing.groups.get(port.group?)?.wire.as_ref()?.body);
        if found != [expected] || notches.iter().any(|port| wire_in(port) != Some(port.body)) {
            let wires: Vec<Option<usize>> = notches.iter().map(|port| wire_in(port)).collect();
            wrong.push(format!("{main}found {found:?}, its wire in {wires:?}, expected {expected:?}\n"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// `Port::group` of a program whose readers all read their value by its own name, a structure in it, worked out by hand: each terminal
/// that a wire reaches or leaves with what the wire at it reaches; the notch `x` of the loop with the readers of `x` outside.
#[test]
fn the_ports_of_a_program_without_a_second_name_have_these_wires() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.abs(x)\n    y = loop carry c = 0.0 {\n        \
                t = core.add(c, x)\n        next c = t\n        until true\n    }\n    z = core.neg(a)\n}\n\nlayout {\n    \
                wire z -> ? at (400, 200)\n}\n";
    let drawing = drawing_that_says(&[("main.lcf", main)], &["LC5025"]);
    let reached = |port: &crate::Port| {
        let wire = drawing.groups.get(port.group?)?.wire.as_ref()?;
        let direction = if port.input { "to" } else { "from" };
        Some(format!("{direction} {}: {}", if port.name.is_empty() { &port.caption } else { &port.name }, wire.to.join(" ")))
    };
    let mut found: Vec<String> = drawing.ports.iter().filter_map(reached).collect();
    found.sort();
    let expected = [
        "from a: z.x",
        "from c: t.a",
        "from t: next.c",
        "from x: a.x y.x",
        "from x: a.x y.x",
        "from y: fn.y",
        "from z: fn.z",
        "to a.x: a.x y.x",
        "to output y: fn.y",
        "to output z: fn.z",
        "to t.a: t.a",
        "to t.b: t.b",
        "to y.next.c: next.c",
        "to z.x: z.x",
    ];
    assert_eq!(found, expected);
}

/// `Port::group`: an input of the function that only an open wire leaves (spec 11) has the group of that wire.
#[test]
fn a_terminal_that_an_open_wire_alone_leaves_has_its_group() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (z: f64) {\n    z = core.abs(1.0)\n}\n\nlayout {\n    wire x -> ? at (220, 96)\n}\n";
    let drawing = drawing_that_says(&[("main.lcf", main)], &["LC5025"]);
    let port = drawing.ports.iter().find(|port| !port.input && port.value == "x").unwrap();
    let group = port.group.and_then(|group| drawing.groups.get(group)).and_then(|group| group.wire.as_ref());
    assert!(group.is_some_and(|wire| wire.open.is_some()));
}

/// R-2: an input and an output of the function have one name, `err`, and each terminal that gives it has the group of its own wires.
#[test]
fn an_input_and_an_output_of_one_name_have_each_their_group() {
    let main = "labcraft 1\n\nuse time\n\nfn main(err: error = none) -> (late: error, err: error) {\n    err = time.wait(1 s, err: err)\n    \
                late = time.wait(2 s, err: err)\n}\n";
    let drawing = drawing_of(main);
    for (frame, from) in [(true, "fn.err"), (false, "err.err")] {
        let port = drawing.ports.iter().find(|port| !port.input && port.value == "err" && port.frame == frame).unwrap();
        let group = port.group.and_then(|group| drawing.groups.get(group)).and_then(|group| group.wire.as_ref());
        assert_eq!(group.and_then(|wire| wire.from.as_deref()), Some(from));
    }
}

/// `docs/cli.md` 7.2, notation 4: the wire of `x` bears the name `x`, and the input `x` has its group, also when the entry of `layout`
/// that routes `x -> n` has it drawn after the wire of what reads `n`.
#[test]
fn a_routed_wire_keeps_its_name_and_its_group_beside_a_reader_of_its_output() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (n: f64, z: f64) {\n    n = x\n    z = core.add(n, 1.0)\n}\n\n\
                layout {\n    wire x -> n via (100, 40)\n}\n";
    let drawing = drawing_of(main);
    assert_eq!(wire_into(&drawing, "fn.n").map(|wire| (wire.from.as_deref(), wire.value.as_str())), Some((Some("fn.x"), "x")));
    let port = drawing.ports.iter().find(|port| !port.input && port.name == "x").unwrap();
    let group = port.group.and_then(|group| drawing.groups.get(group)).and_then(|group| group.wire.as_ref());
    assert_eq!(group.and_then(|wire| wire.from.as_deref()), Some("fn.x"));
}

/// The wires of one value are one group, which bears the name of its first wire: first those to a node or to an output, in the
/// canonical order of their lines (spec 5.2), whatever the order of the text, then those into a structure for what is read inside,
/// then those that go back, then those that the file routes. A wire to what reads an output bound by a second name (`n = x`), or a
/// further name of it (`j = n`), names the group only when every wire of the group is one.
#[test]
fn a_reader_of_an_output_gives_no_name_to_a_wire_that_another_names() {
    let routed = "    wire x -> n via (100, 40)\n";
    let looped = "    m = x\n    a = core.abs(m)\n    n = x\n    z = loop carry s = 0.0 {\n        t = core.add(s, n)\n        next s = t\n        \
                  until true\n    }\n";
    for (outputs, body, layout, input, expected) in [
        ("n: f64, z: f64", "    n = x\n    z = core.add(n, 1.0)\n", "", "fn.n", "x"),
        ("n: f64, z: f64", "    n = x\n    z = core.add(n, 1.0)\n", routed, "fn.n", "x"),
        ("n: f64, w: f64", "    m = x\n    n = x\n    z = core.add(n, 1.0)\n    w = core.add(z, m)\n", routed, "fn.n", "m"),
        ("n: f64, m: f64", "    n = x\n    m = n\n", routed, "fn.n", "x"),
        ("n: f64, z: f64", "    n = x\n    j = n\n    z = core.abs(j)\n", routed, "fn.n", "x"),
        // The wire into the loop is of `n`, and bears what the line of `n` reads. The point of `x -> n` is far from every wire: a
        // point on the wire into the loop would make `x -> n` a branch of that wire, put before `m -> a`.
        ("n: f64, a: f64, z: f64", looped, "    wire m -> a via (100, 40)\n    wire x -> n via (601, 403)\n", "fn.n", "m"),
        // No output is read here. In canonical order, `m`, `p`, `q`: the first reader reads `m`. Then `b`, `m`, `a`: it reads `x`.
        ("p: f64, q: f64", "    m = x\n    p = core.abs(m)\n    q = core.abs(x)\n", "", "p.x", "m"),
        ("a: f64, b: f64", "    m = x\n    a = core.abs(m)\n    b = core.abs(x)\n", "", "a.x", "x"),
    ] {
        let layout = if layout.is_empty() { String::new() } else { format!("\nlayout {{\n{layout}}}\n") };
        let main = format!("labcraft 1\n\nuse core\n\nfn main(x: f64) -> ({outputs}) {{\n{body}}}\n{layout}");
        let drawing = drawing_of(&main);
        assert_eq!(wire_into(&drawing, input).map(|wire| wire.value.as_str()), Some(expected), "{main}");
    }
}

/// Notation 5: read inside a structure, an output bound by a second name enters it as any outer value does: a wire outside, up
/// to the structure, and one inside, from the notch to the reader, a `yield` too.
#[test]
fn an_output_bound_by_a_second_name_enters_a_structure_by_a_notch() {
    let looped = "loop carry s = 0.0 {\n        t = core.add(s, n)\n        next s = t\n        until true\n    }";
    let chosen = "match on {\n        true => yield n\n        false => yield 0.0\n    }";
    for (structure, reader) in [(looped, "t.b"), (chosen, "yield.0")] {
        let main = format!("labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (n: f64, z: f64) {{\n    n = x\n    z = {structure}\n}}\n");
        let drawing = drawing_of(&main);
        assert_eq!(wire_into(&drawing, "z.x").and_then(|wire| wire.from.as_deref()), Some("fn.x"), "{main}");
        // A wire that leaves a notch does not start its value.
        assert_eq!(wire_into(&drawing, reader).map(|wire| wire.starts), Some(false), "{main}");
    }
}

/// R-2, the exception: `err` is an input and an output, so what reads it reads the input, also where a second name binds the
/// output.
#[test]
fn a_name_that_is_an_input_and_an_output_is_wired_from_the_input() {
    let main = "labcraft 1\n\nuse time\n\nfn main(err: error = none) -> (late: error, err: error) {\n    e1 = time.wait(1 s, err: err)\n    \
                late = time.wait(2 s, err: err)\n    err = e1\n}\n";
    let drawing = drawing_of(main);
    let start = |input: &str| wire_into(&drawing, input).and_then(|wire| wire.from.as_deref());
    assert_eq!((start("late.err"), start("fn.err")), (Some("fn.err"), Some("e1.err")));
}

/// The waypoints of a `via` are kept, in the frame of the wire (spec 11).
#[test]
fn a_via_is_kept() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.neg(x)\n}\n\nlayout {\n    wire x -> y via (100, 40)\n}\n";
    let drawing = drawing_of(main);
    let (frame, ..) = drawing.bodies[0].frame;
    let found = branches(wire_of(&drawing, "x"));
    assert!(found[0].iter().any(|&(x, _)| x == frame + 10_000), "{found:?}");
    // The wire is marked as the file's; the body is not, since no node of it is placed.
    assert!(wire_of(&drawing, "x").wire.as_ref().unwrap().via);
    assert!(!drawing.bodies[0].from_file);
}

/// #885: a name that is both a node and an output designates the one that the value goes to (spec 11): `wire o -> o` is the
/// wire from the node `o` to the output `o`, which keeps its waypoints. Worked out by hand from notation 2.2, across then
/// down from the source: the wire runs at the height of its source to 200, then goes to the height 56, for each place
/// across of the one waypoint. `wire a -> o` is the wire to the node `o`, the output `o` having another value.
#[test]
fn a_via_to_an_output_with_the_name_of_its_node_is_kept() {
    let main = "labcraft 1\n\nuse core\n\nfn main() -> (o: f64) {\n    o = core.mul(5, 2)\n}\n\nlayout {\n    frame size (328, 184)\n    node o at (56, 88)\n";
    for x in [120, 200] {
        let drawing = drawing_of(&format!("{main}    wire o -> o via ({x}, 56)\n}}\n"));
        let origin = drawing.bodies[0].origin;
        let paths = reader_paths(&drawing, "o");
        let [path] = paths.as_slice() else { panic!("{paths:?}") };
        let height = path[0].1;
        let vertical = [(origin.0 + x * 100, height), (origin.0 + x * 100, origin.1 + 5_600)];
        assert!(path.windows(2).any(|pair| pair == vertical), "{vertical:?} in {path:?}");
        assert!(wire_of(&drawing, "o").wire.as_ref().unwrap().via);
    }
    let read = "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (o: f64) {\n    o = core.neg(a)\n}\n\nlayout {\n    wire a -> o via (100, 40)\n}\n";
    let drawing = drawing_of(read);
    assert_eq!(["a", "o"].map(|value| wire_of(&drawing, value).wire.as_ref().unwrap().via), [true, false]);
}

/// #885: a loop named as the output, whose carry has that name too. An entry without a terminal designates the wire that
/// reaches an input without a name (spec 11): the one to the output, not the one to `next o` inside, the input `o` of the
/// loop. The same for a value that goes to the output `o` and, by its input `a`, to a node `o` in a loop. The entries
/// `wire o -> o` and `wire x -> o` that the file routes are read from the wires marked as the file's.
#[test]
fn a_via_to_an_output_with_the_name_of_a_loop_and_of_its_carry_is_kept() {
    let routed = |body: &str, outputs: &str, entry: &str| -> Vec<(usize, String)> {
        let text =
            format!("labcraft 1\n\nuse core\n\nfn main(xs: [f64], a: f64) -> ({outputs}) {{\n{body}}}\n\nlayout {{\n    {entry} via (600, 16)\n}}\n");
        let drawing = drawing_of(&text);
        let wires = drawing.groups.iter().filter_map(|group| group.wire.as_ref());
        let marked = wires.flat_map(|wire| wire.vias.iter().zip(&wire.entries).filter(|(via, _)| **via).map(|(_, entry)| (wire.body, entry.clone())));
        marked.map(|(body, entry)| (body, entry.unwrap_or_default())).collect()
    };
    let sum = "    o = for v in xs, carry o = a {\n        next o = core.add(o, v)\n    }\n";
    assert_eq!(routed(sum, "o: f64", "wire o -> o"), [(0, "o -> o".to_owned())]);
    let kept = "    o = for v in xs, carry o = a {\n        next o = o\n    }\n";
    assert_eq!(routed(kept, "o: f64", "wire o -> o"), [(0, "o -> o".to_owned())]);
    let both = "    x = core.neg(a)\n    r = for v in xs {\n        o = core.add(x, v)\n        collect o\n    }\n    o = x\n";
    assert_eq!(routed(both, "o: f64, r: [f64]", "wire x -> o"), [(0, "x -> o".to_owned())]);
    assert_eq!(routed(both, "o: f64, r: [f64]", "wire x -> o.a").len(), 1);
}

/// An entry that ends at a place routes the wire to that input (spec 11): an element of an array, a value of a variadic
/// parameter or of a variant, the selector of a `match`. One value that reaches a node twice through inputs without a name
/// is one wire for an entry without the number, which routes each. Worked out by hand from spec 11.
#[test]
fn a_via_to_a_place_is_kept() {
    let main = "labcraft 1\n\nuse string\n\nfn main(x: string, z: string, n: i64) -> (y: [string], w: [string], s: string, r: f64, v: Reading) {\n    \
                k = [x, z]\n    d = [x, x]\n    t = string.concat(z, x, x)\n    m = match n {\n        _ => yield 1.0\n    }\n    \
                q = Reading.Pair(z, x)\n    y = k\n    w = d\n    s = t\n    r = m\n    v = q\n}\n";
    let reading = "labcraft 1\n\ntype Reading = enum { Pair(string, string), Empty }\n";
    let routed = |value: &str, entry: &str| -> Vec<String> {
        let text = format!("{main}\nlayout {{\n    {entry} via (1, 30)\n}}\n");
        let drawing = drawing_with(&[("main.lcf", &text), ("Reading.lct", reading)]);
        let wire = wire_of(&drawing, value).wire.clone().unwrap();
        wire.vias.iter().zip(&wire.entries).filter(|(via, _)| **via).filter_map(|(_, entry)| entry.clone()).collect()
    };
    assert_eq!(routed("x", "wire x -> k.0"), ["x -> k.0"]);
    assert_eq!(routed("z", "wire z -> k.1"), ["z -> k.1"]);
    assert_eq!(routed("x", "wire x -> d.1"), ["x -> d.1"]);
    assert_eq!(routed("x", "wire x -> d"), ["x -> d.0", "x -> d.1"]);
    assert_eq!(routed("x", "wire x -> t.parts.2"), ["x -> t.parts.2"]);
    assert_eq!(routed("x", "wire x -> t.parts"), ["x -> t.parts.1", "x -> t.parts.2"]);
    assert_eq!(routed("x", "wire x -> t"), ["x -> t.parts.1", "x -> t.parts.2"]);
    assert_eq!(routed("x", "wire x -> q.1"), ["x -> q.1"]);
    assert_eq!(routed("n", "wire n -> m.0"), ["n -> m"]);
    // `02` is the place 2 (spec 5.2).
    assert_eq!(routed("x", "wire x -> t.parts.02"), ["x -> t.parts.2"]);
}

/// The paths of the readers of a value, in the order of its wires.
fn reader_paths(drawing: &crate::Drawing, value: &str) -> Vec<Vec<(i64, i64)>> {
    wire_of(drawing, value).wire.as_ref().unwrap().readers.iter().map(|(_, path)| path.clone()).collect()
}

/// A wire whose first waypoint lies on a wire of its value is a branch of it: it starts at that point, its junction, and
/// the trunk is drawn once (notation 2.4).
#[test]
fn a_branch_starts_at_its_junction() {
    let plain = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.neg(x)\n    b = core.abs(a)\n    y = core.neg(b)\n    z = core.abs(a)\n}\n";
    let before = drawing_of(plain);
    let (fx, fy, ..) = before.bodies[0].frame;
    // A point of the trunk of `a` on a horizontal segment, on the grid of units, from its first reader's path.
    let trunk = reader_paths(&before, "a").into_iter().next().unwrap();
    let (start, end) = trunk.windows(2).map(|pair| (pair[0], pair[1])).find(|(p, q)| p.1 == q.1 && (q.0 - p.0).abs() >= 300).unwrap();
    let junction = (((start.0.min(end.0) - fx) / 100 + 1) * 100 + fx, start.1);
    assert!(junction.0 < start.0.max(end.0));
    let (jx, jy) = ((junction.0 - fx) / 100, (junction.1 - fy) / 100);
    let routed = format!("{plain}\nlayout {{\n    wire a -> z via ({jx}, {jy})\n}}\n");
    let drawing = drawing_of(&routed);
    let group = wire_of(&drawing, "a");
    let wire = group.wire.as_ref().unwrap();
    assert_eq!(wire.vias, [false, true]);
    assert_eq!(wire.entries, [Some("a -> b.x".to_owned()), Some("a -> z.x".to_owned())]);
    let paths = reader_paths(&drawing, "a");
    // The branch runs along the trunk to its junction, then leaves it.
    assert!(crate::route::prefix_to(&paths[0], junction).is_some(), "{paths:?}");
    let to_junction = paths[1].iter().position(|&point| point == junction).unwrap();
    assert_eq!(paths[1][..to_junction], crate::route::prefix_to(&paths[0], junction).unwrap()[..to_junction]);
    assert_ne!(paths[1].get(to_junction + 1).map(|point| point.1), Some(junction.1), "it leaves the trunk downward: {paths:?}");
    let circles: Vec<(i64, i64)> = group
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Circle { x, y, .. } => Some((*x, *y)),
            _ => None,
        })
        .collect();
    assert!(circles.contains(&junction), "{circles:?}");
}

/// From inside a structure, `wire stop -> n` is the part from the notch to `until`, and it keeps its waypoints (spec 11).
#[test]
fn a_via_inside_a_structure_is_kept() {
    let plain = "labcraft 1\n\nfn main(s: bool) -> (z: bool) {\n    z = loop carry a = s {\n        next a = a\n        until s\n    }\n}\n";
    let drawing = drawing_of(plain);
    let inner = drawing.groups.iter().find_map(|group| group.wire.as_ref().filter(|wire| wire.value == "s" && wire.body != 0)).unwrap();
    assert_eq!(inner.entries, [Some("s -> z".to_owned())]);
    assert_eq!(inner.vias, [false]);
    let body = inner.body;
    let (fx, fy, ..) = drawing.bodies[body].frame;
    let (ox, oy) = drawing.bodies[body].origin;
    let routed = format!("{plain}\nlayout {{\n    wire s -> z via (16, 4) (40, 4)\n}}\n");
    let drawing = drawing_of(&routed);
    let inner = drawing.groups.iter().find_map(|group| group.wire.as_ref().filter(|wire| wire.value == "s" && wire.body != 0)).unwrap();
    assert_eq!(inner.vias, [true]);
    let path = &inner.readers[0].1;
    let (ox2, oy2) = drawing.bodies[inner.body].origin;
    assert!(
        path.contains(&(ox2 + 1_600, oy2 + 400)) && path.contains(&(ox2 + 4_000, oy2 + 400)),
        "{path:?}, frame {:?} origin {:?}",
        (fx, fy),
        (ox, oy)
    );
}

// The view state of the viewer (notation 5.2, commands.md 6.5): arms in tabs, a structure unfolded, a node in standard
// view.

const ARMS: &str = "labcraft 1

use core

fn main(x: f64, n: i64) -> (y: f64) {
    y = match n {
        0 => yield x
        1 => {
            a = core.add(x, 1.0)
            b = core.mul(a, 2.0)
            yield b
        }
        _ => yield 0.0
    }
}
";

fn drawn_with(view: &ViewState) -> crate::Drawing {
    let (checked, names) = checked(&[("main.lcf", ARMS)]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, view, &DiagramLimits::default()) else { panic!() };
    drawing
}

#[test]
fn an_export_unfolds_every_arm() {
    let drawing = drawn_with(&ViewState::default());
    assert!(drawing.arms.is_empty() && drawing.tabs.is_empty());
    assert!(drawing.groups.iter().all(|group| group.within.is_none()));
}

#[test]
fn in_tabs_the_arms_lie_on_one_another_in_a_frame_as_large_as_the_largest() {
    let unfolded = drawn_with(&ViewState::default());
    let tabs = drawn_with(&ViewState { tabs: true, ..ViewState::default() });
    let structure = tabs.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap();
    let key = tabs.placed[structure].key.clone();
    assert_eq!(
        tabs.arms.iter().map(|arm| (arm.structure.as_str(), arm.arm, arm.within)).collect::<Vec<_>>(),
        [(key.as_str(), 0, None), (key.as_str(), 1, None), (key.as_str(), 2, None)]
    );
    assert_eq!(tabs.tabs.iter().map(|tab| tab.arm).collect::<Vec<_>>(), [0, 1, 2]);
    // The tabs side by side in one row, inside the frame.
    let frame = &tabs.placed[structure];
    assert!(tabs.tabs.windows(2).all(|pair| pair[0].y == pair[1].y && pair[0].x + pair[0].width < pair[1].x));
    assert!(tabs.tabs.iter().all(|tab| tab.x > frame.x && tab.x + tab.width < frame.x + frame.width));
    // One wall: an arm draws no box (notation 5.2). Each arm its place, all from one corner, and the frame holds the
    // largest; the nodes of the second arm are within it.
    assert!(
        tabs.groups.iter().filter(|group| group.arm.is_some()).all(|group| group.shapes.iter().all(|shape| !matches!(shape, Shape::Rect { .. })))
    );
    let boxes: Vec<(i64, i64, i64, i64)> = frame.holds.iter().map(|&body| tabs.bodies[body].frame).collect();
    assert_eq!(boxes.len(), 3);
    assert!(boxes.iter().all(|&(x, y, width, _)| (x, y, width) == (boxes[0].0, boxes[0].1, boxes[0].2)));
    let deepest = boxes.iter().map(|&(_, y, _, height)| y + height).max().unwrap();
    assert!(deepest < frame.y + frame.height);
    assert!(boxes[1].3 > boxes[0].3);
    let inner: Vec<&crate::Placed> = tabs.placed.iter().filter(|placed| placed.body == frame.holds[1]).collect();
    assert_eq!(inner.len(), 2);
    assert!(inner.iter().all(|placed| placed.y > boxes[1].1 && placed.y + placed.height < boxes[1].1 + boxes[1].3));
    // Lower than unfolded, where the three arms stand one above the other.
    assert!(frame.height < unfolded.placed[structure].height);
    // Every group inside an arm says which; the others none.
    for group in &tabs.groups {
        let body = match (&group.wire, group.placed.map(|placed| &tabs.placed[placed])) {
            (Some(wire), _) => wire.body,
            // The squares on the edges of the structure, which every arm shares (notation 5.2).
            (None, Some(placed)) if group.terminals.as_ref().is_some_and(|of| of.arm.is_none()) => placed.body,
            // The terminals of the frame of an arm, over its wires: in that arm.
            (None, Some(placed)) if group.arm.is_none() && group.node.is_empty() => {
                assert!(group.within.is_some_and(|arm| placed.holds.contains(&frame.holds[arm])), "{:?}", group.within);
                continue;
            }
            (None, Some(placed)) if group.arm.is_none() => placed.body,
            (None, Some(_)) => continue,
            // The terminals of the function, over its wires.
            (None, None) if group.node.is_empty() => 0,
            (None, None) => panic!("a group with neither a node nor a wire"),
        };
        let arm = frame.holds.iter().position(|&held| held == body);
        assert_eq!(group.within, arm, "{}", group.node);
    }
}

#[test]
fn a_structure_unfolded_or_a_node_in_standard_view_is_a_state_of_the_view() {
    let tabs = drawn_with(&ViewState { tabs: true, ..ViewState::default() });
    let key = tabs.arms[0].structure.clone();
    let unfolded = drawn_with(&ViewState { tabs: true, unfolded: [key].into(), ..ViewState::default() });
    assert_eq!(unfolded, drawn_with(&ViewState::default()));
    let add = tabs.placed.iter().find(|placed| placed.holds.is_empty() && placed.body != 0).unwrap();
    let standard = drawn_with(&ViewState { tabs: true, standard: [add.key.clone()].into(), ..ViewState::default() });
    let wider = standard.placed.iter().find(|placed| placed.key == add.key).unwrap();
    assert!(wider.width > add.width, "{} {}", wider.width, add.width);
}

#[test]
fn a_name_of_a_terminal_shows_from_75_percent_and_a_title_always() {
    let drawing = drawn_with(&ViewState::default());
    // The title alone, then the terminals of the function over its wires (notation 5).
    let edges = drawing.groups.iter().filter(|group| group.wire.is_none() && group.placed.is_none()).flat_map(|group| group.shapes.iter());
    let details: Vec<(String, crate::Detail)> = drawing
        .loose
        .iter()
        .chain(edges)
        .filter_map(|shape| match shape {
            Shape::Text { runs, detail, .. } => Some((runs.iter().map(|run| run.text.as_str()).collect(), *detail)),
            _ => None,
        })
        .collect();
    assert_eq!(
        details,
        [
            ("fn main".to_owned(), crate::Detail::Title),
            // The `?` of an input without a default, as the text of any constant.
            ("?".to_owned(), crate::Detail::Label),
            ("x".to_owned(), crate::Detail::Name),
            ("?".to_owned(), crate::Detail::Label),
            ("n".to_owned(), crate::Detail::Name),
            ("y".to_owned(), crate::Detail::Name)
        ]
    );
    assert!(crate::Detail::Name.shown_at(0.75) && !crate::Detail::Name.shown_at(0.74));
    assert!(crate::Detail::Label.shown_at(0.4) && !crate::Detail::Label.shown_at(0.39) && crate::Detail::Title.shown_at(0.01));
}

/// `LC7005` (notation 2.1): two nodes that the file places one over the other, in one body. `core.add` is a D of
/// 16 across (its file of `libs/core`, `top 1`), so its block spans x to x + 16: at 100 and 115 the blocks share one unit
/// across and all their height; at 100 and 116 they only touch.
#[test]
fn two_nodes_that_the_file_places_one_over_the_other_get_lc7005() {
    let main = |second: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64, c: f64) -> (y: f64) {{\n    ab = core.add(a, b)\n    y = core.add(ab, c)\n}}\n\n\
             layout {{\n    node ab at (100, 40)\n    node y at ({second}, 40)\n}}\n"
        )
    };
    let warnings = drawing_of(&main("115")).warnings;
    assert_eq!(warnings.len(), 1, "{warnings:?}");
    let warning = &warnings[0];
    assert_eq!(warning.code(), labcraft_types::Code::Lc7005);
    assert!(warning.message.starts_with("node `y` overlaps node `ab`"), "{}", warning.message);
    // The entry of `y`: line 12 of the file (1 `labcraft`, 3 `use`, 5 `fn`, 10 `layout {`, 11 `node ab`, 12 `node y`).
    assert_eq!(warning.span.map(|span| span.start.line), Some(12));
    assert_eq!(warning.file, "main.lcf");
    assert!(drawing_of(&main("116")).warnings.is_empty());
    // A node that the file does not place moves out of the way and is never named.
    let unplaced = "labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64, c: f64) -> (y: f64) {\n    ab = core.add(a, b)\n    y = core.add(ab, c)\n}\n\n\
                    layout {\n    node ab at (100, 40)\n}\n";
    assert!(drawing_of(unplaced).warnings.is_empty());
    // Three in a diagonal, `y` at (100, 100), `w` at (105, 105), `a` at (110, 110), each 16 across, 32 down: from the
    // left `y`, `w`, `a`. `w` overlaps `y`; `a` overlaps both, and names the nearest above it, `w` (105 against 100).
    let diagonal = "labcraft 1\n\nuse core\n\nfn main(p: f64, q: f64, r: f64, s: f64) -> (y: f64) {\n    a = core.add(p, q)\n    \
                    w = core.add(a, r)\n    y = core.add(w, s)\n}\n\nlayout {\n    node a at (110, 110)\n    node w at (105, 105)\n    \
                    node y at (100, 100)\n}\n";
    let messages: Vec<String> = drawing_of(diagonal).warnings.iter().map(|warning| warning.message.clone()).collect();
    assert_eq!(messages.len(), 2, "{messages:?}");
    assert!(messages[0].starts_with("node `w` overlaps node `y`"), "{messages:?}");
    assert!(messages[1].starts_with("node `a` overlaps node `w`"), "{messages:?}");
}

/// Notation 4: a name is never written twice side by side. `period` at `text.medium` 10 is 6 cells of 6, 36 units, and
/// needs 4 more on each side: 44. Its halfway repeat (N-3) needs a horizontal past the first name three times that, 132,
/// which neither branch has. In hundredths:
/// - a first run of 200, a drop, a run of 40: the name goes on the first run, unless the wire leaves a terminal that
///   shows it;
/// - a first run of 10, too short, a drop, a last run of 80: the name goes on the last run, unless the branch ends at a
///   terminal that shows it.
#[test]
fn a_wire_has_no_name_beside_a_terminal_that_shows_it() {
    let count = |branch: Vec<(i64, i64)>, start: bool, end: bool| {
        let mut obstacles = crate::names::Obstacles::default();
        crate::wire_names("period", "ink.muted", &[branch], (start, &[end]), &mut obstacles).len()
    };
    let long_first = || vec![(0, 0), (20000, 0), (20000, 4000), (24000, 4000)];
    assert_eq!(count(long_first(), false, false), 1);
    assert_eq!(count(long_first(), true, false), 0);
    let long_last = || vec![(0, 0), (1000, 0), (1000, 4000), (9000, 4000)];
    assert_eq!(count(long_last(), false, false), 1);
    assert_eq!(count(long_last(), false, true), 0);
    // Two branches sharing their trunk: a run of 5, too short, a drop, a run of 295 that holds the first name, then the
    // second branch goes on down. The run of 295 is the longest past the first segment of the second branch, but it is
    // the trunk that holds the first name: no second name there.
    let mut obstacles = crate::names::Obstacles::default();
    let first = vec![(0, 0), (500, 0), (500, 1000), (30000, 1000)];
    let second = vec![(0, 0), (500, 0), (500, 1000), (30000, 1000), (30000, 3000)];
    assert_eq!(crate::wire_names("period", "ink.muted", &[first, second], (false, &[false, false]), &mut obstacles).len(), 1);
}

/// Notation 5, 7: the function has a frame without fill; a wire leaves the centre of a terminal of a frame, under its
/// name, which lies on a ground of the fill of its frame, so that the wire shows when the name does not.
#[test]
fn the_frame_of_the_function_has_no_fill_and_its_wires_leave_the_centre_of_its_terminals() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.neg(x)\n}\n";
    let drawing = drawing_of(main);
    // Its outline, with no fill, then its title.
    assert!(
        matches!(drawing.loose.first(), Some(Shape::Rect { paint, .. }) if paint.fill.is_none() && paint.stroke_token() == Some("frame.stroke")),
        "{:?}",
        drawing.loose
    );
    assert!(matches!(drawing.loose.get(1), Some(Shape::Text { .. })), "{:?}", drawing.loose);
    let (left, _, width, _) = drawing.bodies[0].frame;
    // The terminal is inside the square of 12 on the edge: 6, its half of 3, less 1 that the two share (notation 5).
    assert_eq!(branches(wire_of(&drawing, "x"))[0].first().map(|point| point.0), Some(left + 800));
    assert_eq!(branches(wire_of(&drawing, "y"))[0].last().map(|point| point.0), Some(left + width - 800));
    let ground_of = |name: &str| {
        drawing
            .groups
            .iter()
            .flat_map(|group| group.shapes.iter())
            .find_map(|shape| match shape {
                Shape::Text { runs, ground, .. } if runs.iter().map(|run| run.text.as_str()).collect::<String>() == name => *ground,
                _ => None,
            })
            .unwrap()
    };
    // `x`: from the half terminal of 6 and an outline of 1, 4 after its centre, so that it never covers the terminal, 12 from
    // the edge, to where its route starts: 16 before the name, one cell at 10 (6.02) and 4 after it, 26.02 from the edge; a
    // line at 10 high, 11.64.
    let ground = ground_of("x");
    assert_eq!((ground.token, ground.x, ground.width, ground.height), ("canvas.fill", left + 1200, 2602 - 1200, 1164));
    // `y` on the right, from where its route ends to the half terminal and its outline.
    let ground = ground_of("y");
    assert_eq!((ground.token, ground.x + ground.width), ("canvas.fill", left + width - 1200));
    // The terminals of the arms of a `match`, one level down: an arm has no box, it is on the fill of the frame of its
    // `match` (notation 5.2).
    let arms = drawn_with(&ViewState::default());
    let tokens: std::collections::BTreeSet<&str> = arms
        .groups
        .iter()
        .filter(|group| group.wire.is_none() && group.node.is_empty() && group.placed.is_some())
        .flat_map(|group| group.shapes.iter())
        .filter_map(|shape| match shape {
            Shape::Text { ground: Some(ground), .. } => Some(ground.token),
            _ => None,
        })
        .collect();
    assert_eq!(tokens.into_iter().collect::<Vec<_>>(), ["frame.fill.1"]);
}

/// Notation 5.2: the number of arms never sets the width of the frame. Nine arms that each yield a constant: their row of
/// tabs would be wider than the frame, so a selector stands for it, its parts each shown with its arm.
#[test]
fn tabs_that_do_not_hold_give_way_to_a_selector() {
    let ty = "labcraft 1\n\ntype Range = enum { Millivolts, Volts, TenVolts, HundredVolts, Kilovolts, Milliamps, Amps, Ohms, Kiloohms }\n";
    let arms: String = ["Millivolts", "Volts", "TenVolts", "HundredVolts", "Kilovolts", "Milliamps", "Amps", "Ohms", "Kiloohms"]
        .iter()
        .map(|variant| format!("        Range.{variant} => yield 1.0\n"))
        .collect();
    let main = format!("labcraft 1\n\nfn main(range: Range) -> (scale: f64) {{\n    scale = match range {{\n{arms}    }}\n}}\n");
    let (checked, names) = checked(&[("main.lcf", &main), ("Range.lct", ty)]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let Drawn::Drawing(drawing) =
        draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState { tabs: true, ..ViewState::default() }, &DiagramLimits::default())
    else {
        panic!()
    };
    let structure = drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap();
    let frame = &drawing.placed[structure];
    // The tabs alone, at 10 a cell and 4 on each side, 4 apart: `Range.Millivolts` is 16 cells, 96.33 + 8; the nine far
    // past the frame, whose width they no longer set.
    assert!(drawing.tabs.iter().all(|tab| tab.kind != crate::TabKind::Tab));
    let names_of: Vec<&str> = drawing.tabs.iter().filter(|tab| tab.kind == crate::TabKind::Name).map(|tab| tab.caption.as_str()).collect();
    assert_eq!(names_of.len(), 9);
    // A value of an enumeration shows its variant alone (notation 3.1).
    assert_eq!(names_of[1], "Volts");
    // Each title shows with its arm, between its two steps, round: from the first, `‹` goes to the last.
    for tab in &drawing.tabs {
        assert!(tab.when.is_some());
        assert!(tab.x >= frame.x && tab.x + tab.width <= frame.x + frame.width, "{tab:?} {frame:?}");
    }
    let first = drawing.tabs.iter().find(|tab| tab.kind == crate::TabKind::Name).unwrap();
    let steps: Vec<usize> = drawing.tabs.iter().filter(|tab| tab.kind == crate::TabKind::Step && tab.when == first.when).map(|tab| tab.arm).collect();
    let rank = |arm: usize| drawing.arms[arm].arm;
    assert_eq!(steps.iter().map(|&arm| rank(arm)).collect::<Vec<_>>(), [8, 1]);
}

/// Notation 2.7, 5.2: the `+` that the canvas draws after the last tab, or after the `›` of a selector, stays in the frame:
/// the row leaves its room, a gap and a square as high as a tab (4 + 20), before the margin of the frame (12). The row of
/// a selector, which the frame cannot hold, and a row of short tabs that sets the width of the frame.
#[test]
fn the_plus_after_the_tabs_stays_in_the_frame() {
    let ty = "labcraft 1\n\ntype Range = enum { Millivolts, Volts, TenVolts, HundredVolts, Kilovolts, Milliamps, Amps, Ohms, Kiloohms }\n";
    let variants = ["Millivolts", "Volts", "TenVolts", "HundredVolts", "Kilovolts", "Milliamps", "Amps", "Ohms", "Kiloohms"];
    let arms = |count: usize| -> String {
        let mut arms: String = variants.iter().take(count).map(|variant| format!("        Range.{variant} => yield 1.0\n")).collect();
        if count < variants.len() {
            arms.push_str("        _ => yield 0.0\n");
        }
        arms
    };
    for (count, selector) in [(9, true), (2, false)] {
        let main = format!("labcraft 1\n\nfn main(r: Range) -> (scale: f64) {{\n    scale = match r {{\n{}    }}\n}}\n", arms(count));
        let (checked, names) = checked(&[("main.lcf", &main), ("Range.lct", ty)]);
        assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
        let Drawn::Drawing(drawing) =
            draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState { tabs: true, ..ViewState::default() }, &DiagramLimits::default())
        else {
            panic!()
        };
        assert_eq!(drawing.tabs.iter().any(|tab| tab.kind == crate::TabKind::Name), selector);
        for tab in &drawing.tabs {
            let frame = &drawing.placed[tab.structure];
            // The `+`: 4 after the tab, 20 wide; then the margin of 12 inside the edge.
            assert!(tab.x + tab.width + 400 + 2000 <= frame.x + frame.width - 1200, "{tab:?} {frame:?}");
        }
        // The title of the selector keeps its 13 cells and its padding: 78.27 + 8.
        if selector {
            let name = drawing.tabs.iter().find(|tab| tab.kind == crate::TabKind::Name).unwrap();
            assert!(name.width >= 8627, "{}", name.width);
        }
    }
}

/// Notation 3.2, 4.1: the tooltip of a terminal says its name and its exact type, and the default of an input that no
/// argument wires; that of a wire, its name and its type.
#[test]
fn a_terminal_tells_its_type_and_its_default() {
    let f = "labcraft 1\n\nfn f(x: f64[V], k: f64 = 2.0, err: error = none) -> (y: f64[V], err: error) {\n    y = x\n    err = err\n}\n";
    let main = "labcraft 1\n\nuse core\nuse time\n\nfn main(x: f64[V]) -> (y: f64[V], e: error, w: error, s: f64[V]) {\n    y, e1 = f(x)\n    e = time.wait(1 s, err: e1)\n    w = time.wait(2 s)\n    s = core.add(x, y)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("f.lcf", f)]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    let texts: Vec<&str> = drawing.hints.iter().map(|hint| hint.text.as_str()).collect();
    // A parameter of a primitive whose type in the table has no variable says it, wired or not: `duration`, not the
    // `f64[s]` that the constant settles. One with a variable says what the call settles: `a: f64[V]` for `core.add`.
    for expected in ["x: f64[V]", "k: f64\ndefault: 2.0", "y: f64[V]", "duration: duration", "a: f64[V]", "b: f64[V]"] {
        assert!(texts.contains(&expected), "{expected:?} in {texts:?}");
    }
    // The `err` of `f`, and that of the second `time.wait`, which the table of the primitive gives (spec appendix A).
    assert_eq!(texts.iter().filter(|text| **text == "err: error\ndefault: none").count(), 2, "{texts:?}");
    assert_eq!(wire_of(&drawing, "x").wire.as_ref().unwrap().ty, "f64[V]");
    assert_eq!(wire_of(&drawing, "e1").wire.as_ref().unwrap().ty, "error");
}

/// `docs/cli.md` 7.2: an error that names a node is outlined around that node, though the groups of the terminals of the
/// frames come between the groups of the nodes; and the SVG has no node without a name.
#[test]
fn a_mark_outlines_its_own_node_and_the_svg_has_no_unnamed_node() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64[V], n: i32) -> (y: f64[V], z: f64) {\n    a = core.neg(x)\n    y = match n {\n        0 => yield a\n        _ => yield x\n    }\n    z = core.neg(2.0)\n}\n";
    let mut drawing = drawing_of(main);
    let mut diagnostic = labcraft_types::Diagnostic::new(labcraft_types::Code::Lc2102, "m", "main.lcf");
    diagnostic.node = Some(labcraft_types::Node { name: Some("a".to_owned()), text: "a = core.neg(x)".to_owned() });
    crate::mark(&mut drawing, &[diagnostic]);
    let placed = drawing.placed.iter().zip(drawing.groups.iter().filter(|group| group.is_node())).find(|(_, group)| group.node == "a").unwrap().0;
    let Some(Shape::Rect { x, y, .. }) = drawing.marks[0].shapes.first() else { panic!("{:?}", drawing.marks) };
    // 3 around its block (notation 4.2).
    assert_eq!((*x, *y), (placed.x - 300, placed.y - 300));
    let svg = crate::svg(&drawing, crate::Theme::Light);
    assert!(!svg.contains("data-node=\"\""), "{svg}");
    // The terminals of the arms are in their `data-arm`: each arm has its frame and its terminals.
    assert_eq!(svg.matches("data-arm=\"0\"").count(), 2);
}

/// `docs/cli.md` 7.2: a carry with no `next` outlines its loop, not the frame of the function; of two loops of one name, each in an arm,
/// the one at fault, also when its clauses are on lines of their own.
#[test]
fn a_carry_with_no_next_outlines_its_loop() {
    let alone = "    k2, y = for x in xs, carry k = g {\n        s = core.mul(x, k)\n        last s\n    }\n";
    let arms = "    y = match n {\n        0 => {\n            k2, z = for x in xs, carry k = g {\n                s = core.mul(x, k)\n                next k = s\n                last s\n            }\n            yield z\n        }\n        _ => {\n            k2, z = for x in xs, carry k = g {\n                s = core.mul(x, k)\n                last s\n            }\n            yield z\n        }\n    }\n";
    let split = "    y = match n {\n        0 => {\n            k2, z = for x in xs, carry k = g {\n                s = core.mul(x, k)\n                next k = s\n                last s\n            }\n            yield z\n        }\n        _ => {\n            k2, z = for\n                x in xs,\n                carry k = g\n            {\n                s = core.mul(x, k)\n                last s\n            }\n            yield z\n        }\n    }\n";
    // The line where the loop at fault starts.
    for (body, line) in [(alone, 6), (arms, 16), (split, 16)] {
        outlines_the_node_on("n: i32, xs: [f64], g: f64", body, "LC4003", line);
    }
}

/// `docs/cli.md` 7.2: of two nodes of one name, each in an arm, a mistake inside the first outlines that one, also when a node of another
/// name starts between its first line and the mistake.
#[test]
fn a_mistake_inside_a_structure_outlines_it_past_a_node_of_another_name() {
    let body = "    y = match n {\n        0 => {\n            z = match m {\n                0 => {\n                    a = core.abs(x)\n                    yield a\n                }\n                _ => yield (x, x)\n            }\n            yield z\n        }\n        _ => {\n            z = core.abs(x)\n            yield z\n        }\n    }\n";
    outlines_the_node_on("n: i32, m: i32, x: f64", body, "LC3006", 8);
}

/// That the only mark of a function of `body`, whose one mistake is `code`, is the outline of the node that starts on `line`; 5 lines
/// come before the body.
fn outlines_the_node_on(inputs: &str, body: &str, code: &str, line: u32) {
    let main = format!("labcraft 1\n\nuse core\n\nfn main({inputs}) -> (y: f64) {{\n{body}}}\n");
    let (checked, _) = checked(&[("main.lcf", &main)]);
    let mut drawing = drawing_that_says(&[("main.lcf", &main)], &[code]);
    crate::mark(&mut drawing, checked.report.diagnostics());
    let its = drawing.placed.iter().find(|placed| placed.line == line).unwrap();
    // 3 around its block (notation 4.2).
    let around = (its.x - 300, its.y - 300, its.width + 600, its.height + 600);
    let [mark] = &drawing.marks[..] else { panic!("{:?}", drawing.marks) };
    let [Shape::Rect { x, y, width, height, .. }] = &mark.shapes[..] else { panic!("{mark:?}") };
    assert_eq!((*x, *y, *width, *height), around, "{main}");
}

/// The only mark, of `code`, in the SVG of a function: its `<g>`.
fn mark_in_svg(signature: &str, body: &str, code: &str) -> String {
    let main = format!("labcraft 1\n\nuse core\n\nfn main{signature} {{\n{body}}}\n");
    let (checked, _) = checked(&[("main.lcf", &main)]);
    let mut drawing = drawing_that_says(&[("main.lcf", &main)], &[code]);
    crate::mark(&mut drawing, checked.report.diagnostics());
    let svg = crate::svg(&drawing, crate::Theme::Light);
    assert_eq!(svg.matches("<g data-code").count(), 1, "{svg}");
    let (_, mark) = svg.split_once("<g data-code").unwrap();
    format!("<g data-code{}", mark.split_once("</g>").unwrap().0)
}

/// Notation 5, `docs/cli.md` 7.2: a wire in error runs under the name of each terminal of a frame and its unit, as any wire: its mark
/// draws them again over it, and no other name. The default stands outside (notation 2), where no wire runs: not drawn again.
#[test]
fn a_wire_in_error_runs_under_the_names_of_its_terminals() {
    let sum = "        s = core.add(x, c)\n";
    let in_loop = format!("    y = for x in xs {{\n{sum}        last s\n    }}\n");
    let in_arm = format!("    y = match n {{\n        0 => {{\n    {sum}            yield s\n        }}\n        _ => yield x\n    }}\n");
    let collected = "    latest = for r in readings {\n        s = core.mul(r, gain)\n        collect s\n    }\n";
    for (signature, body, code, over, not) in [
        ("(readings: [f64], gain: f64) -> (latest: f64)", collected, "LC3003", &["latest"][..], &["gain", "readings", "r"][..]),
        ("(c: f64[A], x: f64[V] = 2.0 V) -> (y: f64[V])", "    y = core.add(x, c)\n", "LC3002", &["x", "[V]", "c", "[A]"], &["y"]),
        ("(xs: [f64[V]], c: f64[A]) -> (y: f64[V])", &in_loop, "LC3002", &["x", "c"], &["y", "xs"]),
        ("(n: i32, x: f64[V], c: f64[A]) -> (y: f64[V])", &in_arm, "LC3002", &["x", "c"], &["y", "n"]),
    ] {
        let mark = mark_in_svg(signature, body, code);
        let texts: Vec<&str> = mark
            .split('<')
            .filter(|part| part.starts_with("text") || part.starts_with("tspan"))
            .filter_map(|part| part.split_once('>'))
            .map(|(_, text)| text.trim())
            .collect();
        for name in over {
            assert_eq!(texts.iter().filter(|text| *text == name).count(), 1, "{name} once in {texts:?}: {mark}");
        }
        assert!(not.iter().all(|name| !texts.contains(name)), "{texts:?}: {mark}");
        assert!(mark.rfind("<path") < mark.find("<text"), "the names over the wires: {mark}");
        assert!(!mark.contains(">2.0"), "the default is outside: {mark}");
    }
}

/// Whether the mark of the unit error of `node`, which adds a volt that it reads from `x` and the ampere `c`, is its two wires drawn
/// again up to it, and nothing else (`docs/cli.md`, 7.2).
fn marks_both_wires(outputs: &str, body: &str, node: &str) -> bool {
    let main = format!("labcraft 1\n\nuse core\n\nfn main(x: f64[V], c: f64[A]) -> ({outputs}) {{\n{body}}}\n");
    let (checked, _) = checked(&[("main.lcf", &main)]);
    let mut drawing = drawing_that_says(&[("main.lcf", &main)], &["LC3002"]);
    let wires = [("a", "fn.x"), ("b", "fn.c")].map(|(input, from)| {
        let form = format!("{node}.{input}");
        let wire = wire_into(&drawing, &form).unwrap_or_else(|| panic!("no wire into {form}"));
        assert_eq!(wire.from.as_deref(), Some(from), "{main}");
        wire.readers.iter().find(|(to, _)| to.as_ref() == Some(&form)).unwrap().1.clone()
    });
    crate::mark(&mut drawing, checked.report.diagnostics());
    let [mark] = &drawing.marks[..] else { panic!("{:?}", drawing.marks) };
    let again =
        |(shape, path): (&Shape, &Vec<(i64, i64)>)| matches!(shape, Shape::Wire { points, style } if points == path && style.token == "mark.invalid");
    let marked: Vec<&Shape> = mark.shapes.iter().filter(|shape| matches!(shape, Shape::Wire { .. })).collect();
    marked.len() == wires.len() && marked.into_iter().zip(&wires).all(again)
}

/// `docs/cli.md` 7.2: the mark of an error is each wire that it names, by the name that the reader at fault reads, which the group need
/// not bear: it bears that of its first wire, here that to the first node that reads the value, in canonical order (spec 5.2).
#[test]
fn an_error_marks_the_wire_by_the_name_that_its_reader_reads() {
    assert!(
        marks_both_wires("n: f64[V], z: f64[V]", "    n = x\n    z = core.add(n, c)\n", "z"),
        "the group is `x`, the reader reads the output `n`"
    );
    // In canonical order, `m`, `p`, `q`; then `a`, `m`, `b`; then `b`, `m`, `a`.
    assert!(
        marks_both_wires("p: f64[V], q: f64[V]", "    m = x\n    p = core.abs(m)\n    q = core.add(x, c)\n", "q"),
        "the group is `m`, `q` reads `x`"
    );
    assert!(
        marks_both_wires("a: f64[V], b: f64[V]", "    m = x\n    a = core.abs(x)\n    b = core.add(m, c)\n", "b"),
        "the group is `x`, `b` reads `m`"
    );
    assert!(
        marks_both_wires("a: f64[V], b: f64[V]", "    m = x\n    a = core.add(m, c)\n    b = core.abs(x)\n", "a"),
        "the group is `x`, `a` reads `m`"
    );
}

/// Notation 3.3, 5.2: a value of an enumeration shows its variant alone, in the title of an arm, on the pill of a
/// constant, in a default and in an array; the terminal gives the type. A variant with data keeps what it binds. The
/// `data-arm` of the SVG keeps the pattern as the text writes it (`docs/cli.md`, 7.2).
#[test]
fn a_value_of_an_enumeration_shows_its_variant_alone() {
    let state = "labcraft 1\n\ntype State = enum { Init, RunStep(i32) }\n";
    let f0 = "labcraft 1\n\nfn f0(v: [State]) -> (w: [State]) {\n    w = v\n}\n";
    let main = "labcraft 1\n\nfn main(s: State, d: State = State.RunStep(3)) -> (t: State, c: i32, a: [State]) {\n    t, c = match s {\n        State.Init => yield (State.Init, 0)\n        State.RunStep(code) => yield (State.Init, code)\n    }\n    a = f0([State.Init, State.Init])\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("State.lct", state), ("f0.lcf", f0)]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let arms: Vec<(&str, &str)> =
        graph.bodies.iter().filter(|body| body.arm.is_some()).map(|body| (body.caption.as_str(), body.pattern.as_str())).collect();
    assert_eq!(arms, [("Init", "State.Init"), ("RunStep(code)", "State.RunStep(code)")]);
    let yielded: Vec<Option<&str>> = graph
        .bodies
        .iter()
        .filter(|body| body.arm.is_some())
        .map(|body| body.right.first().and_then(|terminal| terminal.terminal.constant.as_ref().map(|constant| constant.text.as_str())))
        .collect();
    assert_eq!(yielded, [Some("Init"), Some("Init")]);
    assert_eq!(graph.bodies[0].left[1].terminal.constant.as_ref().map(|constant| constant.text.as_str()), Some("RunStep(\u{2026})"));
    let call = graph.nodes.iter().find(|node| node.inputs.first().is_some_and(|input| input.name == "v")).unwrap();
    assert_eq!(call.inputs[0].constant.as_ref().map(|constant| constant.text.as_str()), Some("[Init, Init]"));
}

/// Notation 5.1: a range is a box that writes each constant bound in its place and `·` for one that a wire gives; the start of a
/// range is not a pill on a wire. The squares themselves are in `tests/crossings.rs`.
#[test]
fn the_terminals_of_a_for_show_what_crosses_the_edge() {
    let main = "labcraft 1\n\nuse core\n\nfn main(values: [f64], n: i32) -> (out: [f64]) {\n    out = for x in values, i in 0..n {\n        y = core.mul(x, 2.0)\n        collect y\n    }\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let body = graph.bodies.iter().find(|body| body.left.iter().any(|terminal| terminal.edge == crate::graph::Edge::In)).unwrap();
    let left: Vec<(crate::graph::Edge, Option<&str>)> = body.left.iter().map(|terminal| (terminal.edge, terminal.start.as_deref())).collect();
    assert_eq!(left, [(crate::graph::Edge::In, None), (crate::graph::Edge::Range, Some("0..\u{B7}"))]);
    // The other forms of a range: both bounds constant, the start wired.
    for (range, inputs, written) in [("0..10", "n: i32", "0..10"), ("a..10", "a: i32", "\u{B7}..10")] {
        let main = format!(
            "labcraft 1\n\nuse core\n\nfn main({inputs}) -> (out: [i32]) {{\n    out = for i in {range} {{\n        j = core.neg(i)\n        collect j\n    }}\n}}\n"
        );
        let (other, names) = self::checked(&[("main.lcf", main.as_str())]);
        let built = self::graph(&other, &names, "main.lcf");
        let starts: Vec<Option<&str>> = built.bodies.iter().flat_map(|body| body.left.iter()).map(|terminal| terminal.start.as_deref()).collect();
        assert!(starts.contains(&Some(written)), "{range}: {starts:?}");
    }
    let drawing = drawing_of(main);
    let texts: Vec<String> = drawing
        .groups
        .iter()
        .flat_map(|group| group.shapes.iter())
        .filter_map(|shape| match shape {
            Shape::Text { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect::<String>()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|text| text == "0..\u{B7}"), "{texts:?}");
    assert!(!texts.iter().any(|text| text == "0"), "{texts:?}");
    // The tooltips of its square: one for each terminal, 8 on each side of its centre, up to the edge or over the square. Inside is
    // `i`; outside, the range as the text writes it.
    let sizes = |text: &str| -> Vec<(i64, i64)> {
        drawing.hints.iter().filter(|hint| hint.text == text && hint.selects.is_none()).map(|hint| (hint.width, hint.height)).collect()
    };
    assert_eq!((sizes("i: i32"), sizes("0..n: i32")), (vec![(1600, 1600)], vec![(1600, 1600)]));
}

/// Notation 4.2: the whole conversion is in the tooltip of what it reaches, an output of the function as an input of a
/// node, and in the `data-conversion` of its wire (`docs/cli.md`, 7.2).
#[test]
fn the_whole_conversion_is_in_the_tooltip_and_the_svg() {
    let main = "labcraft 1\n\nfn main(x: f32) -> (y: f64) {\n    y = x\n}\n";
    let drawing = drawing_of(main);
    let hint = drawing.hints.iter().find(|hint| hint.text.starts_with("y: ")).unwrap();
    assert_eq!(hint.text, "y: f64\nconverted: f32\u{2192}f64");
    let svg = crate::svg(&drawing, crate::Theme::Light);
    assert!(svg.contains("data-conversion=\"f32\u{2192}f64\""), "{svg}");
    let f0 = "labcraft 1\n\nfn f0(v: f64[V]) -> (w: f64[V]) {\n    w = v\n}\n";
    let main = "labcraft 1\n\nfn main(x: f64[mV]) -> (y: f64[V]) {\n    y = f0(x)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("f0.lcf", f0)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    let hint = drawing.hints.iter().find(|hint| hint.text.starts_with("v: ")).unwrap();
    assert_eq!(hint.text, "v: f64[V]\nconverted: f64[mV]\u{2192}f64[V]");
}

/// Notation 4, B1: the wire of a constant node has no name at its start, since the node shows it.
#[test]
fn the_wire_of_a_constant_node_is_not_named_at_its_start() {
    let main = "labcraft 1\n\nuse core\n\nfn main() -> (y: f64) {\n    gain = 2.0\n    y = core.neg(gain)\n}\n";
    let drawing = drawing_of(main);
    let names: Vec<String> = wire_of(&drawing, "gain")
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect::<String>()),
            _ => None,
        })
        .collect();
    assert!(!names.iter().any(|name| name == "gain"), "{names:?}");
}

/// The end of the first branch of the wire that leaves `from` (`fn.a`).
fn end_of(drawing: &crate::Drawing, from: &str) -> (i64, i64) {
    let group = drawing.groups.iter().find(|group| group.wire.as_ref().is_some_and(|wire| wire.from.as_deref() == Some(from))).unwrap();
    *branches(group).first().unwrap().last().unwrap()
}

/// S1 (notation 5): the notches of a loop are in the order of the height of what feeds them outside, not in the order in
/// which the body reads them: `b` is read first, but `a`, above it on the frame of the function, has the upper notch.
#[test]
fn the_notches_follow_what_feeds_them() {
    let main = "labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64) -> (y: f64) {\n    y = loop carry v = 0.0 {\n        s = core.sub(b, a)\n        next v = s\n        until true\n    }\n}\n";
    let drawing = drawing_of(main);
    let (a, b) = (end_of(&drawing, "fn.a"), end_of(&drawing, "fn.b"));
    assert!(a.1 < b.1, "{a:?} {b:?}");
}

/// Notation 5.1: a range whose two bounds are wires has a point for each, the start a place above the end.
#[test]
fn the_two_wired_bounds_of_a_range_enter_at_two_points() {
    let main = "labcraft 1\n\nuse core\n\nfn main(first: i32, n: i32) -> (total: i32) {\n    total = for i in first..n, carry acc = 0 {\n        next acc = core.add(acc, i)\n    }\n}\n";
    let drawing = drawing_of(main);
    let (first, n) = (end_of(&drawing, "fn.first"), end_of(&drawing, "fn.n"));
    assert_eq!(n.1 - first.1, crate::style::compact_pitch(), "{first:?} {n:?}");
    // One wired bound: one point, as before.
    let main = "labcraft 1\n\nuse core\n\nfn main(n: i32) -> (total: i32) {\n    total = for i in 0..n, carry acc = 0 {\n        next acc = core.add(acc, i)\n    }\n}\n";
    let drawing = drawing_of(main);
    let svg = crate::svg(&drawing, crate::Theme::Light);
    assert!(svg.contains("0..\u{B7}"), "{svg}");
    // The wire of `n` ends where `i` leaves inside: at the height of the box, not a place below.
    let start_of_i = *branches(wire_of(&drawing, "i")).first().unwrap().first().unwrap();
    assert_eq!(end_of(&drawing, "fn.n").1, start_of_i.1);
}

/// S1 in nested frames: the notches of an inner loop follow what feeds them at the end, through the notches of the outer
/// one, so that `a` stays above `b` at both levels and their wires do not cross between the frames.
#[test]
fn nested_notches_follow_one_order() {
    let main = "labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64) -> (y: f64) {\n    y = loop carry v = 0.0 {\n        w = loop carry u = 0.0 {\n            s = core.sub(b, a)\n            next u = s\n            until true\n        }\n        next v = w\n        until true\n    }\n}\n";
    let drawing = drawing_of(main);
    // The wires into the inner loop, in the body of the outer one: each from its notch to the notch inside.
    let end_in = |value: &str| -> i64 {
        let group = drawing.groups.iter().find(|group| group.wire.as_ref().is_some_and(|wire| wire.value == value && wire.body == 1)).unwrap();
        branches(group).first().unwrap().last().unwrap().1
    };
    assert!(end_in("a") < end_in("b"));
    let (a, b) = (end_of(&drawing, "fn.a"), end_of(&drawing, "fn.b"));
    assert!(a.1 < b.1, "{a:?} {b:?}");
}

/// Where the title of a frame starts, the frame's own `x`, and the open lines drawn in its header before the title with
/// their color: the mark of its family (notation 5).
fn header_of(shapes: &[Shape]) -> (i64, i64, Vec<(usize, &'static str)>) {
    let Some(Shape::Rect { x: frame, y: top, .. }) = shapes.first() else { panic!("{shapes:?}") };
    let title = shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Text { x, runs, .. } if runs.iter().all(|run| run.token == "node.title") => Some(*x),
            _ => None,
        })
        .unwrap();
    let marks = shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Poly { points, closed: false, paint }
                if points.iter().all(|&(x, y)| x > frame + 900 && x < title && y > top - 1000 && y < top + 2400) =>
            {
                Some((points.len(), paint.stroke_token().unwrap()))
            }
            _ => None,
        })
        .collect();
    (*frame, title, marks)
}

/// Each structure but a loop shows the mark of its family before its title, in the color of its frame, and the title
/// follows it: 12 from the edge (`place.label_start`), a mark of 12 (`frame.mark`) and a gap of 4 (`node.padding`), 28
/// in all. A stem of 2 and a bracket of 4; two arrows of a line and a head each. A `loop` or a `for` has none, its edge
/// says it, and its title is at 12, as that of the frame of the function (notation 5, 10).
#[test]
fn a_structure_shows_the_mark_of_its_family_before_its_title() {
    let main = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], s: bool, err: error = none) -> (ys: [f64], z: f64, w: bool, v: f64, err: error) {\n    ys = for parallel x in xs {\n        y = core.neg(x)\n        collect y\n    }\n    z = match s {\n        true => yield 1.0\n        false => yield 2.0\n    }\n    w = loop carry a = s {\n        next a = a\n        until a\n    }\n    v, e2 = core.div(1.0, 2.0, err)\n    k = handle e2 {\n        ok => yield 0.0\n        _ => yield 1.0\n    }\n    err = none\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!("{:?}", checked.report.diagnostics())
    };
    for (node, start, marks) in [
        ("ys", 2800, vec![(2, "frame.stroke"), (3, "frame.stroke"), (2, "frame.stroke"), (3, "frame.stroke")]),
        ("z", 2800, vec![(2, "frame.stroke"), (4, "frame.stroke")]),
        ("w", 1200, Vec::new()),
        ("k", 2800, vec![(2, "wire.error"), (4, "wire.error")]),
    ] {
        let group = drawing.groups.iter().find(|group| group.node == node && group.arm.is_none()).unwrap();
        let (frame, title, found) = header_of(&group.shapes);
        assert_eq!(title - frame, start, "{node}");
        assert_eq!(found, marks, "{node}");
    }
    let (frame, title, found) = header_of(&drawing.loose);
    assert_eq!((title - frame, found), (1200, Vec::new()));
}

/// Notation 5 (#462): every structure has a band under its header, `frame.band` and `frame.band.error` for a `handle`,
/// and the edge of its family: a loop the snake, one open line of 4 in `frame.stroke` and its head filled in it, and no
/// mark but for `for parallel` (`⇉`, two lines and two heads of 1.5); a `match` or a `handle` a line of 2, in
/// `wire.error` for a `handle`, and its mark (two lines of 1.5); corners of 6 (notation 10). Unfolded, a `match` of two
/// arms draws one line across it in `frame.divider`, and no box for an arm. The frame of the function keeps a line of 1
/// and no band.
#[test]
fn a_structure_has_a_band_and_the_edge_of_its_family() {
    let main = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], s: bool, err: error = none) -> (ys: [f64], z: f64, w: bool, v: f64, err: error) {\n    ys = for parallel x in xs {\n        y = core.neg(x)\n        collect y\n    }\n    z = match s {\n        true => yield 1.0\n        false => yield 2.0\n    }\n    w = loop carry a = s {\n        next a = a\n        until a\n    }\n    v, e2 = core.div(1.0, 2.0, err)\n    k = handle e2 {\n        ok => yield 0.0\n        _ => yield 1.0\n    }\n    err = none\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!("{:?}", checked.report.diagnostics())
    };
    let shapes_of = |node: &str| &drawing.groups.iter().find(|group| group.node == node && group.arm.is_none()).unwrap().shapes;
    // (node, band, edge: Ok(the lines of its mark) for a loop, else the stroke of a line of 2, lines of its mark)
    for (node, band, edge, marks) in [
        ("ys", "frame.band", Ok(()), 4),
        ("w", "frame.band", Ok(()), 0),
        ("z", "frame.band", Err("frame.stroke"), 2),
        ("k", "frame.band.error", Err("wire.error"), 2),
    ] {
        let shapes = shapes_of(node);
        let bands = shapes.iter().filter(|shape| matches!(shape, Shape::Rect { paint, .. } if paint.fill_token() == Some(band))).count();
        assert_eq!(bands, 2, "{node}");
        let snakes = shapes.iter().filter(|shape| matches!(shape, Shape::Poly { closed: false, paint, .. } if paint.width == 400)).count();
        let heads = shapes
            .iter()
            .filter(|shape| matches!(shape, Shape::Poly { closed: true, points, paint } if points.len() == 3 && paint.fill_token() == Some("frame.stroke")))
            .count();
        let lines: Vec<(i64, i64, &str)> = shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Rect { radius, paint, .. } if paint.fill.is_none() => Some((*radius, paint.width, paint.stroke_token().unwrap())),
                _ => None,
            })
            .collect();
        let mark = shapes.iter().filter(|shape| matches!(shape, Shape::Poly { paint, .. } if paint.width == 150)).count();
        assert_eq!(mark, marks, "{node}");
        match edge {
            Ok(()) => {
                assert_eq!((snakes, heads), (1, 1), "{node}");
                assert!(lines.is_empty(), "{node}");
            }
            Err(stroke) => {
                assert_eq!((snakes, heads), (0, 0), "{node}");
                assert_eq!(lines, [(600, 200, stroke)], "{node}");
            }
        }
    }
    let dividers = |node: &str| {
        shapes_of(node).iter().filter(|shape| matches!(shape, Shape::Poly { paint, .. } if paint.stroke_token() == Some("frame.divider"))).count()
    };
    assert_eq!((dividers("z"), dividers("k")), (1, 1));
    assert!(
        drawing.groups.iter().filter(|group| group.arm.is_some()).all(|group| group.shapes.iter().all(|shape| !matches!(shape, Shape::Rect { .. })))
    );
    assert!(matches!(drawing.loose.first(), Some(Shape::Rect { radius: 200, paint, .. }) if paint.width == 100 && paint.fill.is_none()));
    assert!(drawing.loose.iter().all(|shape| !matches!(shape, Shape::Rect { paint, .. } if paint.fill_token() == Some("frame.band"))));
}

/// The snake of a loop (notation 5.1), worked out by hand for a box of 100 by 60 with corners of 6 and a line of 4: it
/// starts on the top at 24 (the corner 6, then 6, the head 8 and the gap 4), goes round clockwise, each corner by three
/// points of its arc at 22.5, 45 and 67.5 degrees (6 times 0.383, 0.707 and 0.924 is 2.29, 4.24 and 5.54, in whole
/// hundredths), and stops at 12, where its head starts: 8 long to 20, 10 wide.
#[test]
fn a_loop_is_a_snake_that_bites_its_tail() {
    let frame = crate::place::FrameAt { x: 0, y: 0, width: 10000, height: 6000, ..crate::place::FrameAt::default() };
    let shapes = crate::snake(&frame, "frame.stroke");
    let [Shape::Poly { points, closed: false, paint }, Shape::Poly { points: head, closed: true, paint: fill }] = shapes.as_slice() else {
        panic!("{shapes:?}")
    };
    assert_eq!((paint.width, paint.stroke_token(), fill.fill_token()), (400, Some("frame.stroke"), Some("frame.stroke")));
    assert_eq!(
        points,
        &[
            (2400, 0),
            (9400, 0),
            (9629, 46),
            (9824, 176),
            (9954, 371),
            (10000, 600),
            (10000, 5400),
            (9954, 5629),
            (9824, 5824),
            (9629, 5954),
            (9400, 6000),
            (600, 6000),
            (371, 5954),
            (176, 5824),
            (46, 5629),
            (0, 5400),
            (0, 600),
            (46, 371),
            (176, 176),
            (371, 46),
            (600, 0),
            (1200, 0),
        ]
    );
    assert_eq!(head, &[(2000, 0), (1200, 500), (1200, -500)]);
}

/// The `until` of a `for` (0.7.0, notation 5.1) is drawn as that of a `loop`: a terminal on the right edge inside the frame,
/// just above the error register, which keeps the bottom line; `wire.connect` names it `k.until` (commands.md 9.2).
#[test]
fn the_until_of_a_for_stands_above_its_error_register() {
    for (head, wire) in [("for x in xs, carry e = err", "x"), ("loop carry e = err", "s")] {
        let main = format!(
            "labcraft 1\n\nfn main(xs: [bool], s: bool, err: error = none) -> (k: error) {{\n    k = {head} {{\n        next e = e\n        until {wire}\n    }}\n}}\n"
        );
        let drawing = drawing_of(&main);
        let port = |name: &str| drawing.ports.iter().find(|port| port.input && port.name == name).unwrap_or_else(|| panic!("{head}: no {name}"));
        let (until, register) = (port("k.until"), port("k.next.e"));
        assert!(until.frame && register.frame, "{head}");
        // On the same edge, the register at the terminal inside of its square, 8 before it (notation 5).
        assert_eq!(until.x, register.x + 800, "{head}: on the same edge");
        assert!(until.y < register.y, "{head}: above the error register");
        let between = drawing.ports.iter().filter(|port| port.input && port.frame && port.x >= register.x && port.y > until.y && port.y < register.y);
        assert_eq!(between.count(), 0, "{head}: just above it");
    }
}

/// A `loop` has no mark, its edge says it (notation 5): the header that sets the width of its frame is `loop` (4 cells
/// at 10, 24.08) and its badge `continue_on_error` (8, then 17 cells at 10, 102.35, and 4 on each side), after 12 and
/// before 12: 166.43, 168 on the grid of 8 (with the mark of a `for parallel` and its gap, 16 more).
#[test]
fn a_loop_has_no_mark_before_its_title() {
    let main = "labcraft 1\n\nfn main(s: bool) -> (z: bool) {\n    z = loop continue_on_error carry a = s {\n        next a = a\n        until a\n    }\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    let group = drawing.groups.iter().find(|group| group.node == "z").unwrap();
    let Some(Shape::Rect { width, .. }) = group.shapes.first() else { panic!() };
    assert_eq!(*width, 16_800);
}

/// The corners of a polyline, worked by hand from notation 4.1: radius 6 (600 hundredths) at most, half of a short side at
/// most, and the ends stay as they are.
#[test]
fn corners_round_by_the_radius_or_half_the_shorter_side() {
    use crate::shape::{Corner, corners};
    // Sides of 30 units: the radius is 6, so the curve starts 6 before the corner and ends 6 after it.
    let long = [(0, 0), (3000, 0), (3000, 3000)];
    assert_eq!(
        corners(&long),
        [Corner::Point((0, 0)), Corner::Round { from: (2400, 0), corner: (3000, 0), to: (3000, 600) }, Corner::Point((3000, 3000))]
    );
    // Sides of 10 units: half of a side is 5, less than 6.
    let short = [(0, 0), (1000, 0), (1000, 1000)];
    assert_eq!(
        corners(&short),
        [Corner::Point((0, 0)), Corner::Round { from: (500, 0), corner: (1000, 0), to: (1000, 500) }, Corner::Point((1000, 1000))]
    );
    // Going back up and left: the signs of the sides give the sides of the curve.
    let back = [(3000, 3000), (3000, 0), (0, 0)];
    assert_eq!(corners(&back)[1], Corner::Round { from: (3000, 600), corner: (3000, 0), to: (2400, 0) });
    assert!(corners(&[]).is_empty());
    assert_eq!(corners(&[(7, 9)]), [Corner::Point((7, 9))]);
}

/// The verdict of the drawing on a wire from the port named `from` to the input named `to` (notation 2.5).
fn verdict_of(drawing: &crate::Drawing, from: &str, to: &str) -> crate::Verdict {
    let end = drawing.ports.iter().position(|port| port.input && port.name == to).unwrap_or_else(|| panic!("no input {to}"));
    verdict_at(drawing, from, end)
}

/// The verdict of the drawing on a wire from the port named `from` to the input at `end` in [`crate::Drawing::ports`].
fn verdict_at(drawing: &crate::Drawing, from: &str, end: usize) -> crate::Verdict {
    let start = drawing.ports.iter().position(|port| !port.input && port.name == from).unwrap_or_else(|| panic!("no output {from}"));
    crate::wiring(drawing, start).into_iter().nth(end).flatten().unwrap_or_else(|| panic!("{from} -> {end} is no wire"))
}

/// The `yield` of the output `name` in the arm `arm`, by its index in [`crate::Drawing::ports`].
fn yield_of(drawing: &crate::Drawing, name: &str, arm: &str) -> usize {
    drawing
        .ports
        .iter()
        .position(|port| port.input && port.frame && port.name == name && port.arm == arm)
        .unwrap_or_else(|| panic!("no yield {name} in {arm}"))
}

fn code_of(verdict: &crate::Verdict) -> &'static str {
    match verdict {
        crate::Verdict::Takes { .. } => "takes",
        crate::Verdict::Refused { refusal, .. } => refusal.code,
    }
}

/// The ports name their ends as `wire.connect` does (commands.md 9.2), and the drawing judges a wire as the command
/// would, from the documents: a carry hides the outer value of its name inside its loop (spec R-3); `array.len` takes an
/// array, whatever its elements (spec A.2); a value from inside a loop reaches outside it through the loop, which takes
/// it out (commands.md 6.7).
#[test]
fn the_drawing_judges_a_wire_by_scope_and_by_family() {
    let main = "labcraft 1\n\nuse array\nuse core\nuse time\n\nfn main(xs: [f64], k: i32, e: error = none) -> (n: i32, out: error) {\n    n = array.len(xs)\n    out = loop carry e = e {\n        d = core.add(1.0, 2.0)\n        f = time.wait(1 s, err: e)\n        next e = f\n        until true\n    }\n}\n";
    let drawing = drawing_of(main);
    // `array.len(array: [T])`, spec A.2.
    let len = "n.array";
    assert_eq!(code_of(&verdict_of(&drawing, "xs", len)), "takes");
    assert_eq!(code_of(&verdict_of(&drawing, "k", len)), "wire.type_mismatch");
    // Inside the loop, `e` is the carry: the input `e` of the function is hidden there.
    let hidden = verdict_of(&drawing, "e", "f.err");
    assert!(matches!(&hidden, crate::Verdict::Refused { refusal, .. } if refusal.code == "wire.out_of_scope"), "{hidden:?}");
    // Out of the loop, the loop takes the value out (commands.md 6.7, `through`): its body is the one exit.
    let out = verdict_of(&drawing, "d", len);
    assert!(matches!(&out, crate::Verdict::Takes { exits, .. } if exits.len() == 1), "{out:?}");
}

/// Spec R-3: in the arm, the line `k = x` binds `k`, and hides the outer `k` though it draws no node. A wire from the outer `k`
/// to `b.b` would write `k` there, which reads `x`, and so would one to `t.b`, in a `for` of that arm. Without that line, both take the
/// wire.
#[test]
fn a_line_that_names_a_wire_hides_the_outer_value_from_a_wire() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    k = core.neg(x)\n    y = match on {\n        true => {\n            k = x\n            b = core.add(k, 1.0)\n            ts = for i in 0..3 {\n                t = core.add(x, 1.0)\n                collect t\n            }\n            yield b\n        }\n        false => yield k\n    }\n}\n";
    let without = main.replace("            k = x\n", "");
    let judged = |main: &str| ["b.b", "t.b"].map(|to| code_of(&verdict_of(&drawing_of(main), "k", to)));
    assert_eq!(judged(main), ["wire.out_of_scope"; 2]);
    assert_eq!(judged(&without), ["takes"; 2]);
}

/// Spec R-2: in the body of the function, `err = e1` binds the output `err` and hides nothing. The input `err` still goes to `e2`, in an
/// arm, which has no line of that name.
#[test]
fn a_line_that_binds_an_output_does_not_hide_the_input_of_its_name() {
    let main = "labcraft 1\n\nuse time\n\nfn main(on: bool, err: error = none) -> (err: error) {\n    e1 = match on {\n        true => {\n            e2 = time.wait(1 s)\n            yield e2\n        }\n        false => yield err\n    }\n    err = e1\n}\n";
    assert_eq!(code_of(&verdict_of(&drawing_of(main), "err", "e2.err")), "takes");
}

/// What the drawing says of a wire from the port `start`, by its index in [`crate::Drawing::ports`], to the input named `to`: `takes`, the code
/// of the refusal, or `no wire` when none starts there.
fn said_of(drawing: &crate::Drawing, start: usize, to: &str) -> &'static str {
    let end = drawing.ports.iter().position(|port| port.input && port.name == to).unwrap_or_else(|| panic!("no input {to}"));
    crate::wiring(drawing, start).into_iter().nth(end).flatten().map_or("no wire", |verdict| code_of(&verdict))
}

/// Spec R-3 and R-4: the notch of `m` shows `a`, what the line `m = a` reads, in a body that binds an `a` of its own: by a clause, a carry, a
/// pattern, a node. That value keeps its name, goes to an input of its body, and hides the `a` of the function there.
#[test]
fn a_value_keeps_its_name_beside_a_notch_that_shows_it() {
    let bodies = [
        "    y = for a in xs {\n        t = core.abs(a)\n        u = core.add(t, m)\n        last u\n    }\n",
        "    a2, y = for x in xs, carry a = 1.0 {\n        t = core.mul(x, a)\n        u = core.add(t, m)\n        next a = t\n        last u\n    }\n",
        "    y = match one {\n        One.Value(a) => {\n            t = core.abs(a)\n            u = core.add(t, m)\n            yield u\n        }\n        One.Empty => yield 0.0\n    }\n",
        "    y = for x in xs {\n        a = core.neg(x)\n        t = core.abs(a)\n        u = core.add(t, m)\n        last u\n    }\n",
    ];
    let mut wrong = Vec::new();
    for body in bodies {
        let main = format!("labcraft 1\n\nuse core\n\nfn main(a: f64, xs: [f64], one: One) -> (y: f64) {{\n    m = a\n{body}}}\n");
        let drawing = drawing_with(&[("main.lcf", main.as_str()), ("One.lct", "labcraft 1\n\ntype One = enum { Value(f64), Empty }\n")]);
        let value = |port: &crate::Port| !port.input && !port.notch && port.value == "a";
        let own = drawing.ports.iter().position(|port| value(port) && port.body != 0).unwrap();
        let outer = drawing.ports.iter().position(|port| value(port) && port.body == 0).unwrap();
        let found = (drawing.ports[own].name.as_str(), said_of(&drawing, own, "u.a"), said_of(&drawing, outer, "u.a"));
        if found != ("a", "takes", "wire.out_of_scope") {
            wrong.push(format!("{body}{found:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Spec R-3: in the arm, the node `spare` hides the input `spare` of the function, which the notch of `n` shows: neither goes to `t`, where the
/// path would read the node. The output of the node keeps its name, and `step`, which the arm does not bind, goes to `t`.
#[test]
fn a_node_that_has_the_text_of_a_notch_hides_the_outer_value() {
    let main = "labcraft 1\n\nuse core\n\nfn main(step: Limits, spare: Limits, on: bool) -> (y: Limits) {\n    n = spare\n    y = match on {\n        true => {\n            spare = core.select(on, n, step)\n            t = core.select(on, spare, step)\n            yield t\n        }\n        false => yield step\n    }\n}\n";
    let drawing = drawing_with(&[("main.lcf", main), ("Limits.lct", LIMITS)]);
    let start = |of: &dyn Fn(&crate::Port) -> bool| drawing.ports.iter().position(|port| !port.input && of(port)).unwrap();
    let of_the_function = |name: &'static str| start(&|port| port.placed.is_none() && port.caption == name);
    let notch = start(&|port| port.notch && port.caption == "spare");
    let said = [of_the_function("spare"), notch, of_the_function("step")].map(|from| said_of(&drawing, from, "t.if_false"));
    assert_eq!(said, ["wire.out_of_scope", "wire.out_of_scope", "takes"]);
    assert_eq!(drawing.ports[start(&|port| !port.frame && port.value == "spare")].name, "spare");
}

const LIMITS: &str = "labcraft 1\n\ntype Limits = struct { low: f64 }\n";

/// Spec R-3: `step.low`, which the notch of `m` shows, is read by `step`. In a body that binds `step`, by a line, a clause, a carry, a pattern or a
/// node, and in the bodies inside that one, the path would read another value: the notch goes to no input there. It goes to one where the
/// name bound is another.
#[test]
fn a_name_bound_in_a_body_hides_the_path_of_a_notch() {
    let arm = |lines: &str| format!("    y = match on {{\n        true => {{\n{lines}        }}\n        false => yield x\n    }}\n");
    let rows = [
        (arm("            NAME = spare\n            a = core.add(x, m)\n            b = core.add(a, step.low)\n            yield b\n"), "b.b"),
        ("    y = for NAME in steps {\n        b = core.add(x, m)\n        last b\n    }\n".to_owned(), "b.a"),
        (
            "    s2, y = for z in xs, carry NAME = spare {\n        b = core.add(z, m)\n        next NAME = NAME\n        last b\n    }\n".to_owned(),
            "b.a",
        ),
        (
            "    y = match pick {\n        Pick.Value(NAME) => {\n            b = core.add(x, m)\n            yield b\n        }\n        Pick.Empty => yield x\n    }\n".to_owned(),
            "b.a",
        ),
        (arm("            NAME = core.select(on, spare, spare)\n            b = core.add(x, m)\n            yield b\n"), "b.a"),
        (
            arm("            NAME = spare\n            ts = for z in xs {\n                b = core.add(z, m)\n                last b\n            }\n            yield ts\n"),
            "b.a",
        ),
        // Two names of one path, each with its notch.
        (format!("    n = step.low\n{}", arm("            NAME = spare\n            b = core.add(n, m)\n            yield b\n")), "b.a"),
    ];
    let mut wrong = Vec::new();
    for (body, to) in &rows {
        for (name, expected) in [("step", "wire.out_of_scope"), ("other", "takes")] {
            let body = body.replace("NAME", name);
            let main = format!(
                "labcraft 1\n\nuse core\n\nfn main(step: Limits, spare: Limits, steps: [Limits], pick: Pick, on: bool, x: f64, xs: [f64]) -> (y: f64) {{\n    m = step.low\n{body}}}\n"
            );
            let pick = "labcraft 1\n\ntype Pick = enum { Value(Limits), Empty }\n";
            let drawing = drawing_with(&[("main.lcf", main.as_str()), ("Limits.lct", LIMITS), ("Pick.lct", pick)]);
            let notches = (0..drawing.ports.len()).filter(|&at| drawing.ports[at].notch && drawing.ports[at].caption == "step.low");
            let said: Vec<&str> = notches.map(|from| said_of(&drawing, from, to)).collect();
            if said.is_empty() || said.iter().any(|&said| said != expected) {
                wrong.push(format!("{body}{said:?}, expected {expected}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// Commands.md 9.2: `x.high` names an output of the node `x`, one without a name (`_`), and is no path: the wire gives that output a name that
/// nothing has (N-14), which the clause `x` of the `for` does not hide. The clause does hide `x`, the other output of that node (R-3).
#[test]
fn a_name_bound_in_a_body_does_not_hide_an_output_named_after_its_node() {
    let main = "labcraft 1\n\nuse core\n\nfn main(a: f64, xs: [f64]) -> (y: f64) {\n    x, _ = pair(a)\n    y = for x in xs {\n        b = core.add(x, 1.0)\n        last b\n    }\n}\n";
    let pair = "labcraft 1\n\nfn pair(v: f64) -> (low: f64, high: f64) {\n    low = v\n    high = v\n}\n";
    let drawing = drawing_with(&[("main.lcf", main), ("pair.lcf", pair)]);
    let start = |name: &str| drawing.ports.iter().position(|port| !port.input && !port.frame && port.name == name).unwrap();
    assert_eq!(["x.high", "x"].map(|from| said_of(&drawing, start(from), "b.a")), ["takes", "wire.out_of_scope"]);
}

/// Commands.md 9.2: the output of a node that only gives the `next x` of a loop is named by its node, bears no value and has the wire to the
/// `next`; a wire goes from it as from another output. That of a structure, which has no signature, has no name.
#[test]
fn an_output_that_gives_a_next_starts_a_wire() {
    let main = "labcraft 1\n\nuse core\n\nfn main(a: f64, on: bool) -> (total: f64, y: f64) {\n    total, s, y = for i in 0..5, carry t = 0.0, carry s = 0.0 {\n        twice = core.mul(a, 2.0)\n        next s = match on {\n            true => yield s\n            false => yield t\n        }\n        next t = core.add(t, a)\n        last twice\n    }\n}\n";
    let drawing = drawing_of(main);
    let port = drawing.ports.iter().find(|port| !port.input && port.name == "@12.result").expect("the output of the `add`");
    assert_eq!((port.value.as_str(), port.group.is_some()), ("", true));
    assert_eq!(["twice.a", "@12.a"].map(|to| code_of(&verdict_of(&drawing, "@12.result", to))), ["takes", "wire.cycle"]);
    let of_the_match: Vec<&str> =
        drawing.ports.iter().filter(|port| port.caption == "next s" && !port.frame).map(|port| port.name.as_str()).collect();
    assert_eq!(of_the_match, [""]);
}

/// Commands.md 6.7 and spec 5.2: a wire out of an arm gives the value as an output of its structure; to a node that
/// feeds the selector of that structure, it closes a cycle, as `wire.connect` says after taking the value out.
#[test]
fn a_wire_out_of_an_arm_to_what_feeds_its_structure_is_a_cycle() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    s = core.add(x, 1.0)\n    c = core.gt(s, 0.0)\n    y = match c {\n        true => {\n            d = core.abs(x)\n            yield d\n        }\n        false => yield x\n    }\n}\n";
    let drawing = drawing_of(main);
    assert_eq!(code_of(&verdict_of(&drawing, "d", "s.b")), "wire.cycle");
}

/// Spec 5.2: a structure waits for the node whose label an `after:` inside it names (R-17), which no wire shows. A wire from what the structure
/// gives, or from a node inside it, to that node closes a cycle.
#[test]
fn a_wire_to_the_node_that_a_structure_waits_for_by_its_label_is_a_cycle() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    #a: a = core.abs(x)\n    b = core.neg(x)\n    w = match on {\n        true => {\n            t = core.neg(x, after: #a)\n            yield t\n        }\n        false => yield x\n    }\n    y = core.add(w, b)\n}\n";
    let drawing = drawing_of(main);
    let said = [("w", "a.x"), ("t", "a.x"), ("w", "b.x")].map(|(from, to)| code_of(&verdict_of(&drawing, from, to)));
    assert_eq!(said, ["wire.cycle", "wire.cycle", "takes"]);
}

/// What the drawing says of a wire between each notch that shows `shown` and the input named `to`, drawn from the notch, then from the input.
fn said_from_notches(drawing: &crate::Drawing, shown: &str, to: &str) -> Vec<&'static str> {
    let end = drawing.ports.iter().position(|port| port.input && port.name == to).unwrap_or_else(|| panic!("no input {to}"));
    let notches = (0..drawing.ports.len()).filter(|&at| drawing.ports[at].notch && drawing.ports[at].caption == shown);
    let verdict = |from: usize, at: usize| crate::wiring(drawing, from).into_iter().nth(at).flatten();
    notches.flat_map(|start| [verdict(start, end), verdict(end, start)]).map(|said| said.map_or("no wire", |said| code_of(&said))).collect()
}

/// Checks [`said_from_notches`] on rows, each of the outputs of the function, its lines, what the notch shows, the input and what is expected.
fn check_the_notches(rows: &[(&str, String, &str, &str, &str)]) {
    let mut wrong = Vec::new();
    for (outputs, lines, shown, to, expected) in rows {
        let main = format!("labcraft 1\n\nuse core\n\nfn main(x: f64, w: f64, xs: [f64], one: One, on: bool) -> ({outputs}) {{\n{lines}}}\n");
        let drawing = drawing_with(&[
            ("main.lcf", main.as_str()),
            ("Limits.lct", LIMITS),
            ("One.lct", "labcraft 1\n\ntype One = enum { Value(f64), Empty }\n"),
            ("limits_of.lcf", "labcraft 1\n\nfn limits_of(v: f64) -> (made: Limits) {\n    made = Limits { low: v }\n}\n"),
        ]);
        let said = said_from_notches(&drawing, shown, to);
        if said.is_empty() || said.iter().any(|said| said != expected) {
            wrong.push(format!("{lines}{shown} -> {to}: {said:?}, expected {expected}\n"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A `for` that reads `r`, the notch of which shows what the line of `r` reads. `name` is its output, `by` the spaces before its lines.
fn reads_r(name: &str, by: &str) -> String {
    format!("{by}{name} = for i in xs {{\n{by}    t = core.add(i, r)\n{by}    last t\n{by}}}\n")
}

/// Commands.md 6.7 and spec 6.2: a wire from a notch into the node that makes the value read there, or into one that feeds that node, closes a
/// cycle. The notch shows what a line reads (R-4): a name, the path of a field, or a name that another line gives. Each name on the way to
/// the node is that of the body of its own line, or of one around (R-3).
#[test]
fn a_wire_from_a_notch_into_what_makes_its_value_is_a_cycle() {
    let read = reads_r("y", "    ");
    let deeper = reads_r("ts", "            ");
    let chain = "    s = core.neg(x)\n    n = s\n    r = n\n";
    check_the_notches(&[
        ("y: f64", format!("    s = core.neg(x)\n    r = s\n{read}"), "s", "s.x", "wire.cycle"),
        ("y: f64", format!("    s = limits_of(x)\n    r = s.low\n{read}"), "s.low", "s.v", "wire.cycle"),
        ("y: f64", format!("{chain}{read}"), "n", "s.x", "wire.cycle"),
        ("y: f64", format!("    s = limits_of(x)\n    n = s\n    r = n.low\n{read}"), "n.low", "s.v", "wire.cycle"),
        ("y: f64", format!("    s = limits_of(x)\n    n = s.low\n    r = n\n{read}"), "n", "s.v", "wire.cycle"),
        ("y: f64", format!("    a = core.abs(x)\n    s = core.neg(a)\n    n = s\n    r = n\n{read}"), "n", "a.x", "wire.cycle"),
        ("y: f64", format!("    a = core.abs(x)\n    s = limits_of(a)\n    r = s.low\n{read}"), "s.low", "a.x", "wire.cycle"),
        // `n` binds an output of the function, which is read back (R-2).
        ("n: f64, y: f64", format!("{chain}{read}"), "n", "s.x", "wire.cycle"),
        // The node and the lines in one arm, then in one loop.
        (
            "y: f64",
            format!(
                "    y = match on {{\n        true => {{\n            s = core.neg(x)\n            n = s\n            r = n\n{deeper}            yield ts\n        }}\n        false => yield x\n    }}\n"
            ),
            "n",
            "s.x",
            "wire.cycle",
        ),
        (
            "y: f64",
            format!(
                "    y = for z in xs {{\n        s = core.neg(z)\n        n = s\n        r = n\n{}        last ts\n    }}\n",
                reads_r("ts", "        ")
            ),
            "n",
            "s.x",
            "wire.cycle",
        ),
        // The arm has an `m` of its own, which the line `n = m` of the function does not read.
        (
            "y: f64",
            format!(
                "    s = core.neg(x)\n    m = s\n    n = m\n    y = match on {{\n        true => {{\n            m = x\n            r = n\n{deeper}            u = core.add(m, ts)\n            yield u\n        }}\n        false => yield x\n    }}\n"
            ),
            "n",
            "s.x",
            "wire.cycle",
        ),
    ]);
}

/// Commands.md 6.7, "A field of a value": an output of the function, an `after:` and the parts of a structure take a value itself. The notch of
/// `r = s.low` shows a path, which none of them takes and an input of a node does.
#[test]
fn a_wire_from_the_notch_of_a_field_goes_only_where_a_field_does() {
    let lines = format!(
        "    s = limits_of(x)\n    r = s.low\n{}    o = x\n    a = core.abs(x)\n    c = for i in xs {{\n        collect i\n    }}\n    t2, u = for i in xs, carry t = 0.0 {{\n        next t = i\n        last i\n    }}\n    v, e = match on {{\n        true => yield (x, w)\n        false => yield (w, x)\n    }}\n",
        reads_r("y", "    ")
    );
    let ends = [
        ("output o", "params.invalid"),
        ("a.after", "params.invalid"),
        ("c", "params.invalid"),
        ("t2.next.t", "params.invalid"),
        ("e", "params.invalid"),
        ("a.x", "takes"),
    ];
    let row = |(to, expected)| ("y: f64, o: f64", lines.clone(), "s.low", to, expected);
    check_the_notches(&ends.map(row));
}

/// What the drawing says of a wire between the value named `from`, a notch or not, and the output `z` of the function, drawn from each end.
fn said_to_z(drawing: &crate::Drawing, from: &str) -> [&'static str; 2] {
    let start = drawing.ports.iter().position(|port| !port.input && port.name == from).unwrap_or_else(|| panic!("no output {from}"));
    let end = drawing.ports.iter().position(|port| port.input && port.name == "output z").unwrap();
    [(start, end), (end, start)].map(|(from, to)| crate::wiring(drawing, from).swap_remove(to).map_or("no wire", |verdict| code_of(&verdict)))
}

/// Spec 5.2 and R-2: reading `z` reads the output `z`, which `z = x` gives. A wire into it from what reads it back, by its name, by a second name or
/// further on, would make that node wait for itself, as `wire.connect` says. A value inside a structure goes out through the structure
/// (commands.md 6.7), which then reads its own output when a body in it reads `z`.
#[test]
fn a_wire_to_an_output_that_its_source_reads_back_is_a_cycle() {
    let arm =
        |lines: &str| format!("    y = match on {{\n        true => {{\n{lines}            yield d\n        }}\n        false => yield x\n    }}\n");
    let each = "    y = for i in xs {\n        d = core.add(i, z)\n        last d\n    }\n";
    let back = "    n = core.neg(z)\n";
    let rows = [
        // The program of #1102.
        ("z: f64", format!("    z = x\n{back}"), "n", "wire.cycle"),
        ("z: f64", "    z = x\n    a = core.neg(z)\n    n = core.abs(a)\n".to_owned(), "n", "wire.cycle"),
        ("z: f64", "    z = x\n    k = z\n    m = k\n    n = core.neg(m)\n".to_owned(), "n", "wire.cycle"),
        ("z: f64", "    z = x\n    n = core.abs(x, after: z)\n".to_owned(), "n", "wire.cycle"),
        ("z: f64", "    s = core.neg(x)\n    z = s\n    n = core.add(x, z)\n".to_owned(), "n", "wire.cycle"),
        ("z: f64, y: f64", format!("    z = x\n{}", arm("            d = core.neg(z)\n")), "d", "wire.cycle"),
        ("z: f64, y: f64", format!("    z = x\n{}", arm("            d = core.neg(z)\n")), "y", "wire.cycle"),
        ("z: f64, y: f64", format!("    z = x\n{}", arm("            k = z\n            d = core.neg(k)\n")), "d", "wire.cycle"),
        // Any value of the loop goes out through the loop, the element of `xs` too.
        ("z: f64, y: f64", format!("    z = x\n{each}"), "d", "wire.cycle"),
        ("z: f64, y: f64", format!("    z = x\n{each}"), "i", "wire.cycle"),
        // The notch shows `k`, a second name of the output.
        ("z: f64, y: f64", format!("    z = x\n    k = z\n    r = k\n{}", reads_r("y", "    ")), "k", "wire.cycle"),
        // `m`, beside what reads `z`; `s`, which `z` reads already; the input `w`.
        ("z: f64", format!("    z = x\n{back}    m = core.abs(x)\n"), "m", "takes"),
        ("z: f64", format!("    s = core.abs(x)\n    z = s\n{back}"), "s", "takes"),
        ("z: f64", format!("    z = x\n{back}"), "w", "takes"),
        // What gives `z` by a node or by a field keeps its readers, under a name of its own (notation 2.4).
        ("z: f64", format!("    z = core.abs(x)\n{back}"), "n", "takes"),
        ("z: f64", format!("    s = limits_of(x)\n    z = s.low\n{back}"), "n", "takes"),
        // The `z` of the loop is the element of `xs` (R-3).
        ("z: f64, y: f64", "    z = x\n    y = for z in xs {\n        d = core.neg(z)\n        last d\n    }\n".to_owned(), "y", "takes"),
    ];
    let mut wrong = Vec::new();
    for (outputs, lines, from, expected) in &rows {
        let main = format!("labcraft 1\n\nuse core\n\nfn main(x: f64, w: f64, xs: [f64], on: bool) -> ({outputs}) {{\n{lines}}}\n");
        let of_a_field = "labcraft 1\n\nfn limits_of(v: f64) -> (made: Limits) {\n    made = Limits { low: v }\n}\n";
        let drawing = drawing_with(&[("main.lcf", main.as_str()), ("Limits.lct", LIMITS), ("limits_of.lcf", of_a_field)]);
        let said = said_to_z(&drawing, from);
        if said != [*expected; 2] {
            wrong.push(format!("{lines}{from} -> z: {said:?}, expected {expected}\n"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    // Nothing gives `z` yet, and `n` reads it.
    let open = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (z: f64) {\n    n = core.neg(z)\n    m = core.neg(x)\n}\n";
    let drawing = drawing_that_says(&[("main.lcf", open)], &["LC4002"]);
    assert_eq!(["n", "m"].map(|from| said_to_z(&drawing, from)), [["wire.cycle"; 2], ["takes"; 2]]);
    // The name of an input reads the input, not the output of that name (R-2).
    let passed = "labcraft 1\n\nuse core\n\nfn main(z: f64, x: f64) -> (z: f64) {\n    n = core.neg(z)\n    z = x\n}\n";
    assert_eq!(said_to_z(&drawing_of(passed), "n"), ["takes"; 2]);
}

/// Commands.md 6.7, "Out of an arm": the line `n = s` stands in an arm or in a loop, and a wire from its notch to a node outside leaves that
/// structure, which gives the value from then on. The wire closes a cycle where that node feeds the structure, though the node does not feed
/// `s` (`c`), and none where the node feeds neither (`d`).
#[test]
fn a_wire_from_the_notch_of_a_line_in_a_structure_is_judged_by_that_structure() {
    let deeper = reads_r("ts", "            ");
    let in_an_arm = format!(
        "    c = core.abs(x)\n    d = core.neg(x)\n    g = core.gt(c, 0.0)\n    s = core.neg(x)\n    y = match g {{\n        true => {{\n            e = core.abs(x)\n            n = s\n            r = n\n{deeper}            yield ts\n        }}\n        false => yield x\n    }}\n"
    );
    let in_a_loop = format!(
        "    c = core.to_i32(x)\n    d = core.neg(x)\n    s = core.neg(x)\n    y = for j in 0..c {{\n        n = s\n        r = n\n{}        last ts\n    }}\n",
        reads_r("ts", "        ")
    );
    let nested = format!(
        "    c = core.abs(x)\n    d = core.neg(x)\n    g = core.gt(c, 0.0)\n    s = core.neg(x)\n    y = match on {{\n        true => {{\n            v = match g {{\n                true => {{\n                    n = s\n                    r = n\n{}                    yield ts\n                }}\n                false => yield x\n            }}\n            yield v\n        }}\n        false => yield x\n    }}\n",
        reads_r("ts", "                    ")
    );
    let mut rows = vec![("y: f64", in_an_arm.clone(), "n", "e.x", "takes")];
    for lines in [in_an_arm, in_a_loop, nested] {
        for (to, expected) in [("c.x", "wire.cycle"), ("s.x", "wire.cycle"), ("d.x", "takes")] {
            rows.push(("y: f64", lines.clone(), "n", to, expected));
        }
    }
    check_the_notches(&rows);
}

/// Spec 6.2, R-2 and R-3: a wire from a notch closes no cycle into a node that does not feed the value read there. No node makes what a carry, a
/// clause, a pattern or an input of the function gives, also where a node of another body has the name of one, nor what the line of an output
/// reads (`err = e1`) for a reader of the input of that name. Where the body of the input binds the name of the notch for another value, the
/// notch does not go there.
#[test]
fn a_wire_from_a_notch_to_what_does_not_make_its_value_is_no_cycle() {
    let read = reads_r("y", "    ");
    let (inner, deeper) = (reads_r("ts", "        "), reads_r("ts", "            "));
    let chain = "    s = core.neg(x)\n    n = s\n    r = n\n";
    let of_a = "        n = a\n        r = n\n";
    check_the_notches(&[
        ("y: f64", format!("    d = core.abs(x)\n{chain}{read}"), "n", "d.x", "takes"),
        ("y: f64", format!("    d = core.abs(x)\n    s = limits_of(x)\n    r = s.low\n{read}"), "s.low", "d.x", "takes"),
        // `q` reads the value already.
        ("y: f64", format!("    s = core.neg(x)\n    n = s\n    q = core.abs(n)\n    r = n\n{read}"), "n", "q.x", "takes"),
        (
            "y: f64, z: f64",
            format!("    a = core.neg(x)\n    y = for a in xs {{\n{of_a}{inner}        last ts\n    }}\n    z = core.abs(a)\n"),
            "n",
            "a.x",
            "takes",
        ),
        (
            "y: f64, z: f64",
            format!(
                "    a = core.neg(x)\n    a2, y = for j in xs, carry a = 0.0 {{\n{of_a}{inner}        next a = j\n        last ts\n    }}\n    z = core.abs(a)\n"
            ),
            "n",
            "a.x",
            "takes",
        ),
        (
            "y: f64, z: f64",
            format!(
                "    a = core.neg(x)\n    y = match one {{\n        One.Value(a) => {{\n            n = a\n            r = n\n{deeper}            yield ts\n        }}\n        One.Empty => yield x\n    }}\n    z = core.abs(a)\n"
            ),
            "n",
            "a.x",
            "takes",
        ),
        (
            "y: f64, z: f64",
            format!(
                "    n = w\n    r = n\n{read}    z = match on {{\n        true => {{\n            w = core.neg(x)\n            yield w\n        }}\n        false => yield x\n    }}\n"
            ),
            "n",
            "w.x",
            "takes",
        ),
        // `n` reads the `m` of the function, `x`, and not the `m` of the arm, which `s` makes.
        (
            "y: f64",
            format!(
                "    m = x\n    n = m\n    s = core.neg(x)\n    y = match on {{\n        true => {{\n            m = s\n            r = n\n{deeper}            u = core.add(m, ts)\n            yield u\n        }}\n        false => yield x\n    }}\n"
            ),
            "n",
            "s.x",
            "takes",
        ),
        // The arm of `q` has an `n` of its own (R-3).
        (
            "y: f64, z: f64",
            format!(
                "{chain}{read}    z = match on {{\n        true => {{\n            n = core.abs(x)\n            q = core.neg(n)\n            yield q\n        }}\n        false => yield x\n    }}\n"
            ),
            "n",
            "q.x",
            "wire.out_of_scope",
        ),
    ]);
    let main = "labcraft 1\n\nuse time\n\nfn main(err: error = none) -> (y: error, err: error) {\n    e1 = time.wait(1 s)\n    r = err\n    y = for i in 0..3 {\n        e2 = time.wait(1 s, err: r)\n        last e2\n    }\n    err = e1\n}\n";
    assert_eq!(said_from_notches(&drawing_of(main), "err", "e1.err"), ["takes"; 2]);
}

/// A chain of 20,000 second names, each with a notch, all judged from the input of the node at its end: a walk of the whole chain for each notch,
/// or a call for each name, takes the time or the stack. No bound on the cost is asserted. Names that read one another in a ring, which no
/// file that checks has, name no node.
#[test]
fn a_long_chain_of_second_names_ends_at_its_node_and_a_ring_at_none() {
    let main = format!(
        "labcraft 1\n\nuse core\n\nfn main(x: f64, xs: [f64]) -> (y: f64) {{\n    s = core.neg(x)\n    n = s\n    r = n\n{}}}\n",
        reads_r("y", "    ")
    );
    let mut drawing = drawing_of(&main);
    let notch = drawing.ports.iter().position(|port| port.notch && port.caption == "n").unwrap();
    let end = drawing.ports.iter().position(|port| port.input && port.name == "s.x").unwrap();
    let (many, first) = (20_000, drawing.ports.len());
    for at in 0..many {
        let next = if at + 1 < many { format!("c{}", at + 1) } else { "s".to_owned() };
        drawing.bodies[0].undrawn_names.insert(format!("c{at}"), (next, None));
        let port = crate::Port { name: format!("c{at}"), caption: format!("c{at}"), ..drawing.ports[notch].clone() };
        drawing.ports.push(port);
    }
    let said = |drawing: &crate::Drawing, code: &str| {
        let verdicts = crate::wiring(drawing, end);
        verdicts[first..].iter().flatten().filter(|&verdict| code_of(verdict) == code).count()
    };
    assert_eq!(said(&drawing, "wire.cycle"), many);
    drawing.bodies[0].undrawn_names.insert(format!("c{}", many - 1), ("c0".to_owned(), None));
    assert_eq!(said(&drawing, "takes"), many);
}

/// Spec 3.4: two number types that meet in one operation give the smallest type that both widen to, so an input of a
/// type variable that the other input settles takes a value that meets it, not only one that fits it: `u16` and `i32`
/// give an `i32`; `i64` and `f64` have none; a change of scale on integers goes through an `f64`. The bound of the
/// variable holds (3.5): an `f64` does not meet a `u8` of `core.and`, nor a `bool` (`Bits`). What the wider type then
/// changes downstream, `wire.connect` judges at the drop (architecture 12.4).
#[test]
fn an_input_of_a_type_variable_takes_what_meets_the_other() {
    let main = "labcraft 1\n\nuse core\n\nfn main(size: u16, small: i32, big: i64, real: f64, flag: bool, volts: i32[V], millis: i32[mV], code: u8) -> (r: i32, s: i64, t: f64[V], h: u8) {\n    r = core.sub(size, small)\n    s = core.sub(big, 1)\n    t = core.add(volts, 2 V)\n    h = core.and(code, 0x80)\n}\n";
    let drawing = drawing_of(main);
    assert_eq!(code_of(&verdict_of(&drawing, "small", "r.b")), "takes");
    assert_eq!(code_of(&verdict_of(&drawing, "flag", "r.b")), "wire.type_mismatch");
    assert_eq!(code_of(&verdict_of(&drawing, "real", "s.b")), "wire.type_mismatch");
    assert_eq!(code_of(&verdict_of(&drawing, "millis", "t.b")), "takes");
    assert_eq!(code_of(&verdict_of(&drawing, "real", "h.b")), "wire.type_mismatch");
    assert_eq!(code_of(&verdict_of(&drawing, "flag", "h.b")), "wire.type_mismatch");
    assert_eq!(code_of(&verdict_of(&drawing, "size", "h.b")), "takes");
}

/// Commands.md 6.7 and spec 5.2: a wire from inside a loop to the `yield` of a `match` that the loop reads takes the
/// value out of the loop, and the `match` would then read what it feeds: a cycle, as `wire.connect` says after the
/// passage. From inside the `match`, or from a value that does not depend on it, the `yield` takes the wire.
#[test]
fn a_wire_out_of_a_loop_to_the_yield_of_what_feeds_the_loop_is_a_cycle() {
    let main = "labcraft 1

use core

fn main(c: bool, k: i32) -> (ys: [i32]) {
    n = match c {
        true => yield 3
        false => {
            m = core.add(k, 1)
            yield m
        }
    }
    ys = for i in 0..n {
        at = core.add(i, 2)
        collect at
    }
}
";
    let drawing = drawing_of(main);
    assert_eq!(code_of(&verdict_at(&drawing, "at", yield_of(&drawing, "n", "true"))), "wire.cycle");
    assert_eq!(code_of(&verdict_at(&drawing, "i", yield_of(&drawing, "n", "true"))), "wire.cycle");
    assert_eq!(code_of(&verdict_at(&drawing, "m", yield_of(&drawing, "n", "false"))), "takes");
    assert_eq!(code_of(&verdict_at(&drawing, "k", yield_of(&drawing, "n", "true"))), "takes");
    // A loop in an arm, its carry to the `yield` of that arm: the arm reads what the loop gives, no cycle.
    let main = "labcraft 1

use time

fn main(c: bool, e0: error = none) -> (out: error) {
    out = match c {
        true => {
            f = loop carry e = e0 {
                g = time.wait(1 s, err: e)
                next e = g
                until true
            }
            yield f
        }
        false => yield e0
    }
}
";
    let drawing = drawing_of(main);
    let verdict = verdict_at(&drawing, "e", yield_of(&drawing, "out", "true"));
    assert!(matches!(&verdict, crate::Verdict::Takes { exits, .. } if exits.len() == 1), "{verdict:?}");
}

// The size of a frame (`frame size`, `frame NAME size`, spec 11): a frame is drawn as large as its entry says, never
// under what its content needs. Expected sizes are those of the same text without the entry, and the entry itself.

const SIZED_FOR: &str = "labcraft 1\n\nfn main(v: [f64]) -> (ys: [f64]) {\n    ys = for x in v {\n        collect x\n    }\n}\n";

fn drawing_with_layout(text: &str, layout: &str) -> crate::Drawing {
    let text = if layout.is_empty() { text.to_owned() } else { format!("{text}\nlayout {{\n    {layout}\n}}\n") };
    let (checked, names) = checked(&[("main.lcf", text.as_str())]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    drawing
}

fn placed_named<'a>(drawing: &'a crate::Drawing, name: &str) -> &'a crate::Placed {
    drawing.placed.iter().find(|placed| placed.name == name).unwrap()
}

#[test]
fn a_structure_larger_than_its_content_is_drawn_as_its_entry_says() {
    let automatic = drawing_with_layout(SIZED_FOR, "");
    let auto = placed_named(&automatic, "ys");
    let auto_size = (auto.width, auto.height - auto.over);
    // Larger by a whole unit each way, whatever the automatic size rounds to.
    let (w, h) = (auto_size.0 / 100 + 100, auto_size.1 / 100 + 100);
    let sized = drawing_with_layout(SIZED_FOR, &format!("frame ys size ({w}, {h})"));
    let placed = placed_named(&sized, "ys");
    assert_eq!((placed.width, placed.height - placed.over), (w * 100, h * 100));
    // The least is the automatic size, with or without the entry.
    assert_eq!(auto.least, auto_size);
    assert_eq!(placed.least, auto_size);
}

#[test]
fn a_structure_smaller_than_its_content_is_drawn_as_without_the_entry() {
    let automatic = drawing_with_layout(SIZED_FOR, "");
    let small = drawing_with_layout(SIZED_FOR, "frame ys size (1, 1)");
    let (a, s) = (placed_named(&automatic, "ys"), placed_named(&small, "ys"));
    assert_eq!((a.width, a.height, a.over, a.least), (s.width, s.height, s.over, s.least));
    assert_eq!((automatic.width, automatic.height), (small.width, small.height));
}

#[test]
fn the_frame_of_the_function_is_as_large_as_its_entry_says() {
    let size = |drawing: &crate::Drawing| {
        let body = &drawing.bodies[0];
        // From the origin of `layout`: the frame starts there and its top is the origin.
        (body.frame.0 + body.frame.2 - body.origin.0, body.frame.1 + body.frame.3 - body.origin.1)
    };
    let automatic = drawing_with_layout(SIZED_FOR, "");
    let auto = size(&automatic);
    assert_eq!(automatic.bodies[0].least, Some(auto));
    let (w, h) = (auto.0 / 100 + 100, auto.1 / 100 + 100);
    let sized = drawing_with_layout(SIZED_FOR, &format!("frame size ({w}, {h})"));
    assert_eq!(size(&sized), (w * 100, h * 100));
    assert_eq!(sized.bodies[0].least, Some(auto));
    // Smaller: nothing changes.
    let small = drawing_with_layout(SIZED_FOR, "frame size (1, 1)");
    assert_eq!(size(&small), auto);
    assert_eq!(small.bodies[0].least, Some(auto));
}

#[test]
fn a_stacked_match_taller_has_its_last_arm_taller() {
    let automatic = drawing_with_layout(ARMS, "");
    let auto = placed_named(&automatic, "y");
    let auto_height = auto.height - auto.over;
    let h = auto_height / 100 + 100;
    let sized = drawing_with_layout(ARMS, &format!("frame y size ({}, {h})", auto.width / 100 + 100));
    let placed = placed_named(&sized, "y");
    assert_eq!(placed.height - placed.over, h * 100);
    let extra = h * 100 - auto_height;
    let arm_height = |drawing: &crate::Drawing, placed: &crate::Placed, arm: usize| drawing.bodies[placed.holds[arm]].frame.3;
    let last = placed.holds.len() - 1;
    assert_eq!(arm_height(&sized, placed, last), arm_height(&automatic, auto, last) + extra);
    assert_eq!(arm_height(&sized, placed, 0), arm_height(&automatic, auto, 0));
}

// A free node beside the nodes that the file places (notation 2.1, "A partial `layout` section"): right of what it reads,
// by a channel, over nothing. A place expected is the one of the entry, then the reaches and the channel of notation 2.2,
// on the grid of 8 of the frame: a D of one value is 16 across and 16 high, its terminals 3 out of it.

/// `y` reads the output of a loop.
const AFTER_A_LOOP: &str = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    total = loop carry acc = x {
        more = core.add(acc, 1.0)
        done = core.gt(more, 5.0)
        next acc = more
        until done
    }
    y = core.neg(total)
}
";

/// In the body of a loop, `z` reads a loop; `enough`, which reads `z`, has a constant left of its block.
const IN_A_LOOP: &str = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    y = loop carry v = x {
        total = loop carry acc = v {
            more = core.add(acc, 1.0)
            done = core.gt(more, 5.0)
            next acc = more
            until done
        }
        z = core.neg(total)
        enough = core.gt(z, 9.0)
        next v = z
        until enough
    }
}
";

/// In an arm, `z` reads a loop.
const IN_AN_ARM: &str = "labcraft 1

use core

fn main(x: f64, n: i64) -> (y: f64) {
    y = match n {
        0 => {
            total = loop carry acc = x {
                more = core.add(acc, 1.0)
                done = core.gt(more, 5.0)
                next acc = more
                until done
            }
            z = core.neg(total)
            yield z
        }
        _ => yield x
    }
}
";

/// Three nodes, each reading the one before it.
const IN_A_ROW: &str = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    a = core.neg(x)
    b = core.neg(a)
    y = core.neg(b)
}
";

/// `p` reads `a`; `q` reads `c`, in the column of `p`, and `r` reads `q`.
const TWO_ROWS: &str = "labcraft 1

use core

fn main(x: f64) -> (p: f64, r: f64) {
    a = core.neg(x)
    c = core.neg(x)
    p = core.neg(a)
    q = core.neg(c)
    r = core.neg(q)
}
";

/// `p` and `q` read `a`; `s` reads nothing of them.
const ONE_SOURCE: &str = "labcraft 1

use core

fn main(x: f64) -> (p: f64, q: f64, s: f64) {
    a = core.neg(x)
    p = core.neg(a)
    q = core.neg(a)
    s = core.neg(x)
}
";

/// `t` reads `s`; `c` and `d`, in the column after that of `t`, read `b`.
const A_LONGER_ROW: &str = "labcraft 1

use core

fn main(x: f64) -> (t: f64, c: f64, d: f64) {
    a = core.neg(x)
    b = core.neg(a)
    c = core.neg(b)
    d = core.neg(b)
    s = core.neg(x)
    t = core.neg(s)
}
";

/// `y` reads two nodes, and runs after a third.
const THREE_SOURCES: &str = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    a = core.neg(x)
    b = core.neg(x)
    c = core.neg(x)
    y = core.add(a, b, after: c)
}
";

/// `p` and `q` each read `a` and `b`, in the other order.
const CROSSED: &str = "labcraft 1

use core

fn main(x: f64) -> (q: f64, p: f64) {
    a = core.neg(x)
    b = core.neg(x)
    p = core.add(a, b)
    q = core.sub(b, a)
}
";

/// Four waits on the error chain, and `out` off it.
const WAITS: &str = "labcraft 1

use core
use time

fn main(a: f64, err: error = none) -> (out: f64, err: error) {
    e1 = time.wait(1 ms, err: err)
    e2 = time.wait(2 ms, err: e1)
    e3 = time.wait(3 ms, err: e2)
    e4 = time.wait(4 ms, err: e3)
    out = core.neg(a)
    err = e4
}
";

/// A node of the error chain that reads one off it.
const A_LATE_PAUSE: &str = "labcraft 1

use core
use time

fn main(t: duration, err: error = none) -> (err: error) {
    e1 = time.wait(1 ms, err: err)
    pause = core.select(true, t, t)
    e2 = time.wait(pause, err: e1)
    e3 = time.wait(3 ms, err: e2)
    err = e3
}
";

/// A row of nodes longer than the error chain below it: `d`, a D of two values, 32 high, reaches down to 40 above the axis.
const OVER_THE_CHAIN: &str = "labcraft 1

use core
use time

fn main(x: f64, err: error = none) -> (d: f64, err: error) {
    a = core.neg(x)
    b = core.neg(a)
    c = core.neg(b)
    d = core.add(c, x)
    e1 = time.wait(1 ms, err: err)
    e2 = time.wait(2 ms, err: e1)
    err = e2
}
";

/// The programs above, each with nodes placed away from where the automatic placement puts them.
const BESIDE_PLACED: [(&str, &str); 16] = [
    (AFTER_A_LOOP, "node total at (400, 40)"),
    (IN_A_LOOP, "node total at (400, 40)"),
    (IN_AN_ARM, "node total at (400, 40)"),
    (IN_A_ROW, "node a at (400, 40)"),
    (IN_A_ROW, "node b at (97, 45)"),
    (TWO_ROWS, "node a at (640, 40)\n    node c at (400, 40)"),
    (TWO_ROWS, "node a at (88, 40)\n    node q at (300, 60)"),
    (ONE_SOURCE, "node a at (400, 40)\n    node s at (440, 48)"),
    // `c` and `d`, then `t`, go right to two places less than a block apart, `t` at the height of the upper of the two.
    (A_LONGER_ROW, "node b at (400, 40)\n    node s at (416, 80)"),
    (THREE_SOURCES, "node a at (300, 40)\n    node b at (200, 40)"),
    (THREE_SOURCES, "node c at (400, 40)"),
    (CROSSED, "node a at (400, 40)"),
    (WAITS, "node e1 at (600, 90)"),
    (WAITS, "node e2 at (600, 90)\n    node out at (700, 90)"),
    (OVER_THE_CHAIN, "node e1 at (200, 120)"),
    (A_LATE_PAUSE, "node pause at (600, 40)"),
];

/// Where the node `name` stands in its frame, as an entry of `layout` gives it, in hundredths.
fn stands(drawing: &crate::Drawing, name: &str) -> (i64, i64) {
    drawing.in_frame(drawing.placed.iter().position(|placed| placed.name == name).unwrap()).unwrap()
}

/// The first whole number of 8 from `x`, in hundredths.
fn on_the_grid(x: i64) -> i64 {
    (x + 799).div_euclid(800) * 800
}

/// The wires between two nodes of one body, as the source and the reader, whose reader is free and starts nearer to its
/// source than the narrowest channel, or left of it, what each reaches across included.
fn too_near(drawing: &crate::Drawing) -> Vec<(String, String)> {
    let key = |node: &crate::routing::Standing| drawing.placed[node.placed.unwrap()].key.clone();
    let mut found = Vec::new();
    for routing in &drawing.routing {
        for &(from, _, to, _) in routing.ends.iter().flatten() {
            let (crate::routing::Anchor::Node(from), crate::routing::Anchor::Node(to)) = (from, to) else { continue };
            let (from, to) = (&routing.nodes[from], &routing.nodes[to]);
            if !to.fixed && to.x - to.left < from.x + from.width + from.right + 1600 {
                found.push((key(from), key(to)));
            }
        }
    }
    found
}

/// The issue: a node that reads a loop placed by the file, and that has no entry, as Arrange on it alone leaves it.
#[test]
fn a_free_node_stands_right_of_the_loop_that_it_reads() {
    let drawing = drawing_with_layout(AFTER_A_LOOP, "node total at (400, 40)");
    let (total, y) = (placed_named(&drawing, "total"), placed_named(&drawing, "y"));
    assert_eq!(stands(&drawing, "total"), (40_000, 4000));
    assert!(y.x >= total.x + total.width + 1600, "`y` at {}, the loop ends at {}", y.x, total.x + total.width);
}

/// The rule over every program above: each free node a channel at least right of each node that feeds it, on the grid of
/// its frame, and over no other node.
#[test]
fn a_free_node_stands_right_of_all_that_it_reads_and_covers_nothing() {
    let mut wrong = Vec::new();
    for (text, layout) in BESIDE_PLACED {
        let drawing = drawing_with_layout(text, layout);
        wrong.extend(too_near(&drawing).into_iter().map(|pair| (layout, "too near", pair)));
        wrong.extend(covered(&drawing).into_iter().map(|pair| (layout, "one over the other", pair)));
        for placed in drawing.placed.iter().filter(|placed| placed.at.is_none()) {
            let (x, _) = stands(&drawing, &placed.name);
            if x % 800 != 0 {
                wrong.push((layout, "off the grid", (placed.key.clone(), x.to_string())));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// `b` after `a`, placed at 400: its block ends at 416, its terminal at 419, then the narrowest channel, 16, and the
/// terminal of `b`, 3: 438, so 440 on the grid. `y`, after `b`, free too: 440 + 38, so 480.
#[test]
fn a_free_node_after_one_that_moved_moves_too() {
    let drawing = drawing_with_layout(IN_A_ROW, "node a at (400, 40)");
    assert_eq!((stands(&drawing, "b").0, stands(&drawing, "y").0), (44_000, 48_000));
}

/// The channel is the one of the automatic placement, wider than the narrowest here. Heights from the bottom of `a`, up
/// negative: `a` gives its value at -8, and `b`, 24 above `a`, at -48. `p` stands lower, its first input level with `a`: it
/// reads `a` at -8 and `b` at 8. `q`, 24 above `p`, reads `b` at -64 and `a` at -48. So the wire of `a` has a vertical
/// segment from -8 to -48, and the wire of `b` one from -64 to 8: they overlap, so they stand 8 apart, with 8 on each side,
/// a channel of 24 (notation 2.2, "Narrow channels"). `a` placed at 400 reaches 416 + 3; then 24, and the terminals of `p`
/// and `q`, 3: 446, so 448 on the grid. The narrowest channel, 16, would give 438, so 440.
#[test]
fn a_free_node_keeps_the_channel_of_the_automatic_placement() {
    let drawing = drawing_with_layout(CROSSED, "node a at (400, 40)");
    assert_eq!((stands(&drawing, "p").0, stands(&drawing, "q").0), (44_800, 44_800));
}

/// `p` goes right of `a`; the others, which read nothing placed further right, keep their places: `q`, of the column of
/// `p`, and `r`, of the column after it.
#[test]
fn a_free_node_that_reads_nothing_further_right_keeps_its_place() {
    let automatic = drawing_with_layout(TWO_ROWS, "");
    let drawing = drawing_with_layout(TWO_ROWS, "node a at (400, 40)");
    assert_eq!(stands(&drawing, "p"), (44_000, stands(&automatic, "p").1));
    for name in ["c", "q", "r"] {
        assert_eq!(stands(&drawing, name), stands(&automatic, name), "{name}");
    }
}

/// `p` and `q`, one over the other in their column, both go to 440, at the heights they had. When the file places `s` on
/// the lower of the two, the lower node goes up, 24 above `s`, and the upper node goes up too, 24 above the lower node.
#[test]
fn nodes_that_moved_right_go_up_out_of_the_way_of_a_placed_one() {
    let automatic = drawing_with_layout(ONE_SOURCE, "");
    let alone = drawing_with_layout(ONE_SOURCE, "node a at (400, 40)");
    for name in ["p", "q"] {
        assert_eq!(stands(&alone, name), (44_000, stands(&automatic, name).1), "{name}");
    }
    let low = stands(&automatic, "p").1.max(stands(&automatic, "q").1);
    let drawing = drawing_with_layout(ONE_SOURCE, &format!("node a at (400, 40)\n    node s at (440, {})", low / 100));
    let (p, q) = (stands(&drawing, "p"), stands(&drawing, "q"));
    assert_eq!((p.0, q.0), (44_000, 44_000));
    assert_eq!((p.1.max(q.1), p.1.min(q.1)), (low - 4000, low - 8000));
    assert_eq!(covered(&drawing), []);
}

/// `t` goes one column right, to the place of the upper of `c` and `d`, which the file does not place either: that one
/// stays, and `t` goes 24 above it.
#[test]
fn a_node_that_moved_right_gives_way_to_a_free_one_that_did_not() {
    let automatic = drawing_with_layout(A_LONGER_ROW, "");
    let (c, d, t) = (stands(&automatic, "c"), stands(&automatic, "d"), stands(&automatic, "t"));
    assert_eq!(t.1, c.1.min(d.1), "`t` at the height of the upper one");
    // 38 from the block of `s` to that of its reader, on the grid.
    let s = c.0 - 4000;
    let drawing = drawing_with_layout(A_LONGER_ROW, &format!("node s at ({}, {})", s / 100, stands(&automatic, "s").1 / 100));
    assert_eq!((stands(&drawing, "c"), stands(&drawing, "d")), (c, d));
    assert_eq!(stands(&drawing, "t"), (c.0, t.1 - 4000));
}

/// How far the block of a wait of [`WAITS`] stands from the left of the one that feeds it, `width` across: its terminal,
/// 3, the narrowest channel, 16, and what the box of its duration reaches left of it, 45.08 (worked out in
/// `a_node_of_the_chain_under_a_placed_node_slides_right`).
fn after_a_wait(width: i64) -> i64 {
    width + 300 + 1600 + 4508
}

/// A node of the chain after one placed further right goes right of it, and those after it, along the axis; past a node off
/// the chain that the file places there.
#[test]
fn a_node_of_the_chain_goes_right_of_the_placed_one_that_feeds_it() {
    let automatic = drawing_with_layout(WAITS, "");
    let (top, width) = (stands(&automatic, "e1").1, placed_named(&automatic, "e1").width);
    let e2 = format!("node e2 at (600, {})", top / 100);
    let drawing = drawing_with_layout(WAITS, &e2);
    let third = on_the_grid(60_000 + after_a_wait(width));
    assert_eq!(stands(&drawing, "e1"), stands(&automatic, "e1"));
    assert_eq!(stands(&drawing, "e3"), (third, top));
    assert_eq!(stands(&drawing, "e4"), (on_the_grid(third + after_a_wait(width)), top));
    // `out`, a D of 16 whose terminal reaches 3, 8 into the block of `e3` across and down: `e3` clears it by the narrowest
    // channel, its box included: 8 + 16 + 3 + 16 + 45.08 = 88.08, so 96 on the grid.
    let drawing = drawing_with_layout(WAITS, &format!("{e2}\n    node out at ({}, {})", third / 100 + 8, top / 100 + 8));
    assert_eq!(stands(&drawing, "e3"), (third + 9600, top));
    assert_eq!(covered(&drawing), []);
    assert!(drawing.warnings.is_empty(), "{:?}", drawing.warnings);
}

/// Two waits on the error chain, then a loop, which reaches higher than they do; and `out` off the chain.
const UP_TO_A_LOOP: &str = "labcraft 1

use core
use time

fn main(a: f64, err: error = none) -> (out: f64, err: error) {
    e1 = time.wait(1 ms, err: err)
    e2 = time.wait(2 ms, err: e1)
    e3 = loop carry e = e2 {
        next e = time.wait(3 ms, err: e)
        until true
    }
    out = core.neg(a)
    err = e3
}
";

/// A placed node over the place of a node of the chain, above what that node reaches, sends it no further. `out`, 16 high,
/// ends 8 above the block of `e2`. The loop, after them, reaches higher than `out` does: under its header, 24, and its
/// margin, 16, it holds a wait as high as `e2`, on the same axis, so its top is 40 at least above that of `e2`.
#[test]
fn a_node_of_the_chain_stays_under_a_placed_node_that_does_not_cover_it() {
    let automatic = drawing_with_layout(UP_TO_A_LOOP, "");
    let (top, width) = (stands(&automatic, "e1").1, placed_named(&automatic, "e1").width);
    assert!(stands(&automatic, "e3").1 <= top - 4000);
    let second = on_the_grid(60_000 + after_a_wait(width));
    let layout = format!("node e1 at (600, {})\n    node out at ({}, {})", top / 100, second / 100 + 8, top / 100 - 24);
    let drawing = drawing_with_layout(UP_TO_A_LOOP, &layout);
    assert_eq!(stands(&drawing, "e2"), (second, top));
    assert_eq!(covered(&drawing), []);
}

/// The next node of the chain that the file places is a wall, for one free node before it and for two: when it stands 8
/// nearer than what the last of them needs, each stops 8 before the place that the one before it asks for, and the narrowest
/// channel is left before the wall. A wall that leaves no room moves nothing.
#[test]
fn a_node_of_the_chain_that_goes_right_stops_before_the_next_placed_one() {
    let automatic = drawing_with_layout(WAITS, "");
    let (top, width) = (stands(&automatic, "e1").1, placed_named(&automatic, "e1").width);
    let second = on_the_grid(60_000 + after_a_wait(width));
    let third = on_the_grid(second + after_a_wait(width));
    let with_wall = |name: &str, x: i64| drawing_with_layout(WAITS, &format!("node e1 at (600, {0})\n    node {name} at ({x}, {0})", top / 100));
    // To the unit above, as an entry is written.
    let wall_after = |last: i64| (last - 800 + after_a_wait(width) + 99) / 100;
    let one = with_wall("e3", wall_after(second));
    assert_eq!(stands(&one, "e2"), (second - 800, top));
    let two = with_wall("e4", wall_after(third));
    assert_eq!((stands(&two, "e2").0, stands(&two, "e3").0), (second - 800, third - 800));
    let none = with_wall("e3", 0);
    assert_eq!(stands(&none, "e2").0, stands(&automatic, "e2").0);
}

/// A node of the chain that goes right under a free node off the chain sends it up. `a`, 24 above the block of `e1`, has its
/// output 64 above the axis, and the row is straight up to `d`, whose first input is 8 below its top: `d`, 32 high, stands
/// 40 above the axis. The block of `e2` reaches 32 above it: `d` goes 24 above that block, 16 up.
#[test]
fn a_free_node_goes_up_out_of_the_way_of_a_node_of_the_chain_that_went_right() {
    let automatic = drawing_with_layout(OVER_THE_CHAIN, "");
    let (e1, d) = (stands(&automatic, "e1"), stands(&automatic, "d"));
    // `e1` as far left of `d` as puts `e2` in the column of `d`, to the unit below.
    let at = (d.0 - after_a_wait(placed_named(&automatic, "e1").width)) / 100;
    let drawing = drawing_with_layout(OVER_THE_CHAIN, &format!("node e1 at ({at}, {})", e1.1 / 100));
    assert_eq!(stands(&drawing, "e2"), (d.0, e1.1));
    assert_eq!(stands(&drawing, "d"), (d.0, d.1 - 1600));
    assert_eq!(covered(&drawing), []);
}

// The height of a terminal of the frame (`input x at y`, `output x at y`, spec 11): a terminal that its entry places is at
// that height, the others keep their order and stay a place (24) apart, and the frame holds them all. Expected heights are
// those of the entries, and the rule of spec 11 for the others.

const TERMINALS_FOR: &str =
    "labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64, c: f64) -> (y: f64, z: f64) {\n    y = core.add(a, b)\n    z = core.mul(b, c)\n}\n";

/// The height of each terminal of the frame of the function, from its origin, and whether it is fixed: inputs, then outputs.
fn frame_terminals(drawing: &crate::Drawing) -> Vec<(String, bool, i64, bool)> {
    let origin = drawing.bodies[0].origin.1;
    drawing
        .ports
        .iter()
        .filter(|port| port.frame && port.body == 0)
        .map(|port| (port.caption.clone(), port.input, port.y - origin, port.fixed))
        .collect()
}

fn height_of(drawing: &crate::Drawing, name: &str, output: bool) -> i64 {
    frame_terminals(drawing).into_iter().find(|(caption, input, _, _)| caption == name && *input == output).unwrap().2
}

#[test]
fn a_terminal_that_its_entry_places_is_at_that_height() {
    let drawing = drawing_with_layout(TERMINALS_FOR, "input b at 400");
    assert_eq!(height_of(&drawing, "b", false), 40_000);
    let fixed: Vec<String> = frame_terminals(&drawing).into_iter().filter(|(_, _, _, fixed)| *fixed).map(|(name, ..)| name).collect();
    assert_eq!(fixed, ["b"]);
    let drawing = drawing_with_layout(TERMINALS_FOR, "output z at 16");
    assert_eq!(height_of(&drawing, "z", true), 1_600);
}

#[test]
fn the_other_terminals_keep_their_order_a_place_apart_around_a_fixed_one() {
    let automatic = drawing_with_layout(TERMINALS_FOR, "");
    let (a, c) = (height_of(&automatic, "a", false), height_of(&automatic, "c", false));
    // `b` fixed where `a` was: `a` and `c` stay in their order, each at least 24 from `b` and from each other.
    let drawing = drawing_with_layout(TERMINALS_FOR, &format!("input b at {}", a / 100));
    let (a2, b2, c2) = (height_of(&drawing, "a", false), height_of(&drawing, "b", false), height_of(&drawing, "c", false));
    assert_eq!(b2, a);
    assert!(a2 < c2, "{a2} {c2}");
    for (one, other) in [(a2, b2), (b2, c2), (a2, c2)] {
        assert!((one - other).abs() >= 2_400, "{one} {other}");
    }
    // A terminal far from the fixed one stays where it was.
    let far = drawing_with_layout(TERMINALS_FOR, "input b at 2000");
    assert_eq!((height_of(&far, "a", false), height_of(&far, "c", false)), (a, c));
}

#[test]
fn the_frame_grows_to_hold_a_terminal_placed_above_or_below_it() {
    let frame = |drawing: &crate::Drawing| {
        let body = &drawing.bodies[0];
        (body.frame.1 - body.origin.1, body.frame.1 + body.frame.3 - body.origin.1)
    };
    let below = drawing_with_layout(TERMINALS_FOR, "input a at 2000");
    assert!(frame(&below).1 >= 200_000 + 1_200, "{:?}", frame(&below));
    let above = drawing_with_layout(TERMINALS_FOR, "output y at -200");
    assert!(frame(&above).0 <= -20_000 - 1_200, "{:?}", frame(&above));
    assert_eq!(height_of(&above, "y", true), -20_000);
}

#[test]
fn the_first_of_two_entries_for_one_terminal_counts() {
    // `check` says `LC5007` of the second; the drawing takes the first, as for a node.
    let text = format!("{TERMINALS_FOR}\nlayout {{\n    input a at 400\n    input a at 800\n}}\n");
    let (checked, names) = checked(&[("main.lcf", text.as_str())]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    assert_eq!(height_of(&drawing, "a", false), 40_000);
}

// The terminals of a block (spec 11.2). The places are 8 apart (800 hundredths) and counted from 1: the terminal of place
// `p` on the left or the right is at height `p × 800`, on the top at `p × 800` from the left. A block is `(top + 1) × 8`
// wide and `(left + 1) × 8` high; without `top` the top side has 4 places (width 40), and without `left` the left side has
// 4 places, 40 high, for a function so small.

const G: &str = "fn g(x: f64) -> (n: i64) {\n    n = 1\n}\n";
const H: &str = "fn h(a: f64, err: error = none) -> (n: i64, err: error) {\n    n = 1\n    err = err\n}\n";

/// The size of the only call of `main` to `callee` (a function of `main.lcf`'s folder), with `terminals` added to it.
fn block_sized(callee: &str, call: &str, terminals: &str) -> crate::size::Sized {
    call_sized(callee, call, terminals, None, true)
}

/// The same, under `band` when given, and whatever `check` says of the section unless `clean`.
fn call_sized(callee: &str, call: &str, terminals: &str, band: Option<&str>, clean: bool) -> crate::size::Sized {
    let callee = format!("labcraft 1\n\n{callee}{terminals}");
    let main = format!("labcraft 1\n\nfn main(v: f64, e: error) -> (r: i64, err: error) {{\n    {call}\n    err = e\n}}\n");
    // The file of the function, by its name.
    let name = callee.split("fn ").nth(1).and_then(|rest| rest.split(['(', '<']).next()).unwrap();
    let file = format!("{name}.lcf");
    let (checked, names) = checked(&[("main.lcf", &main), (&file, &callee)]);
    if clean {
        assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    }
    let graph = graph(&checked, &names, "main.lcf");
    let node = graph.nodes.iter().find(|node| matches!(node.kind, Kind::Call { .. })).unwrap();
    let band = band.map(labcraft_types::text::ShownText::plain);
    Sizer::new(false).size(node, band.as_ref(), None)
}

fn g_sized(terminals: &str) -> crate::size::Sized {
    block_sized(G, "r = g(v)", terminals)
}

fn h_sized(terminals: &str) -> crate::size::Sized {
    block_sized(H, "r, e2 = h(v, err: e)", terminals)
}

#[test]
fn a_block_without_a_section_is_unchanged() {
    let sized = g_sized("");
    assert_eq!((sized.width, sized.height), (4000, 4000));
    assert_eq!((sized.inputs, sized.outputs), (vec![(0, 800)], vec![(4000, 800)]));
    let sized = h_sized("");
    assert_eq!((sized.width, sized.height), (4000, 4000));
    assert!(!sized.top_side);
}

#[test]
fn top_5_gives_a_block_48_wide() {
    // (5 + 1) × 8 = 48; the left side keeps its 4 places by default: (4 + 1) × 8 = 40.
    let sized = g_sized("\nterminals {\n    top 5\n}\n");
    assert_eq!((sized.width, sized.height), (4800, 4000));
    // The terminals stay on their default places: the right edge moved with the width.
    assert_eq!((sized.inputs, sized.outputs), (vec![(0, 800)], vec![(4800, 800)]));
}

#[test]
fn left_3_gives_a_block_32_high_and_left_4_with_a_middle_five_places() {
    // `left 3`: (3 + 1) × 8 = 32.
    assert_eq!(g_sized("\nterminals {\n    left 3\n}\n").height, 3200);
    // `left 4` with `left middle x`: 5 places, (5 + 1) × 8 = 48 high; the middle is place 3, 3 × 8 = 24 from the top.
    let sized = g_sized("\nterminals {\n    left 4\n    left middle x\n}\n");
    assert_eq!((sized.width, sized.height), (4000, 4800));
    assert_eq!(sized.inputs, [(0, 2400)]);
    assert_eq!(sized.outputs, [(4000, 800)]);
    // Without `left`, the side has the 4 places of a small block, and the middle makes it 5: the same.
    let sized = g_sized("\nterminals {\n    left middle x\n}\n");
    assert_eq!((sized.width, sized.height), (4000, 4800));
    assert_eq!(sized.inputs, [(0, 2400)]);
}

#[test]
fn a_terminal_moved_to_the_right_or_the_top_is_drawn_there() {
    // `right 2 x`: the input on the right edge, place 2, 16 from the top; `n` takes the first place that no line took.
    let sized = g_sized("\nterminals {\n    right 2 x\n}\n");
    assert_eq!((sized.inputs, sized.outputs), (vec![(4000, 1600)], vec![(4000, 800)]));
    assert!(!sized.top_side);
    // `top 3 x`: 3 × 8 = 24 from the left, on the top edge.
    let sized = g_sized("\nterminals {\n    top 3 x\n}\n");
    assert_eq!((sized.inputs, sized.outputs), (vec![(2400, 0)], vec![(4000, 800)]));
    assert!(sized.top_side);
    // `top last x`: the top side has 4 places by default, so the last is 4 × 8 = 32.
    assert_eq!(g_sized("\nterminals {\n    top last x\n}\n").inputs, [(3200, 0)]);
    // An output on the left: place 2.
    assert_eq!(g_sized("\nterminals {\n    left 2 n\n}\n").outputs, [(0, 1600)]);
}

#[test]
fn the_err_pair_takes_the_last_place_of_its_sides() {
    // `top 5`: 48 wide, 4 places on the left: the last is 4 × 8 = 32; `a` and `n` take the first, 8.
    let sized = h_sized("\nterminals {\n    top 5\n}\n");
    assert_eq!((sized.width, sized.height), (4800, 4000));
    assert_eq!(sized.inputs, [(0, 800), (0, 3200)]);
    assert_eq!(sized.outputs, [(4800, 800), (4800, 3200)]);
    // A line that moves `a` leaves the pair where it is.
    let sized = h_sized("\nterminals {\n    top 5\n    top 3 a\n}\n");
    assert_eq!(sized.inputs, [(2400, 0), (0, 3200)]);
}

#[test]
fn a_variadic_parameter_on_the_top_or_bottom_side_goes_back_to_the_left() {
    let f = "fn f(values: f64...) -> (s: f64) {\n    s = 0.0\n}\n";
    for side in ["top", "bottom"] {
        let terminals = format!("\nterminals {{\n    top 5\n    {side} 2 values\n}}\n");
        let sized = call_sized(f, "s = f(1.0, 2.0, 3.0)", &terminals, None, false);
        assert_eq!(sized.inputs, [(0, 800), (0, 1600), (0, 2400)], "side={side}");
        assert!(!sized.top_side, "side={side}");
    }
}

#[test]
fn an_input_on_the_top_or_bottom_side_has_a_run_value_bubble() {
    let g = "fn g(x: f64, k: f64) -> (n: i64) {\n    n = 0\n}\n";
    let main = "labcraft 1\n\nfn main(v: f64) -> (r: i64) {\n    r = g(v, 1.0)\n}\n";
    for side in ["top", "bottom"] {
        let other = format!("labcraft 1\n\n{g}\nterminals {{\n    top 5\n    {side} 2 k\n    {side} 3 x\n}}\n");
        let (checked, names) = checked(&[("main.lcf", main), ("g.lcf", &other)]);
        let file = index_of(&checked, "main.lcf");
        let Drawn::Drawing(drawing) = draw(&checked, file, &names, &ViewState::default(), &DiagramLimits::default()) else { panic!() };
        let placed = drawing.placed.iter().position(|p| p.name == "r").expect("call node r");
        let block = &drawing.placed[placed];
        let mut wires = std::collections::BTreeMap::new();
        let mut wire_x = None;
        for (index, group) in drawing.groups.iter().enumerate() {
            if let Some(wire) = &group.wire {
                for (_, points) in &wire.readers {
                    if let Some(&(x, y)) = points.last()
                        && (block.x..=block.x + block.width).contains(&x)
                        && ((side == "top" && (y - block.y).abs() <= crate::style::terminal())
                            || (side == "bottom" && (y - (block.y + block.height)).abs() <= crate::style::terminal()))
                    {
                        wire_x = Some(x);
                        wires.insert(index, crate::Valued { text: "42.0".to_owned(), error: false, title: "42.0".to_owned() });
                    }
                }
            }
        }
        let wire_x = wire_x.expect("wire ending on top/bottom edge");
        let overlay = crate::Overlay { wires, ..crate::Overlay::default() };
        let boxes = crate::input_boxes(&drawing, &overlay, placed);
        assert_eq!(boxes.len(), 1, "side={side}");
        let (_, (left, top, _right, bottom)) = boxes[0];
        assert!(left > wire_x, "bubble must not cover vertical wire on {side}: left={left}, wire_x={wire_x}");
        if side == "top" {
            let limit = block.y - block.above - crate::style::probe_above();
            assert!(bottom <= limit, "top bubble must sit above top pills/lanes: bottom={bottom}, limit={limit}");
        } else {
            let limit = block.y + block.height + block.below + crate::style::probe_above();
            assert!(top >= limit, "bottom bubble must sit below bottom pills/lanes: top={top}, limit={limit}");
        }
        let shapes = crate::inputs_of(&drawing, &overlay, placed);
        assert!(shapes.iter().any(|s| matches!(s, Shape::Text { runs, .. } if runs.iter().any(|r| r.text == "42.0"))), "side={side}");
    }
}

#[test]
fn run_value_bubbles_clear_adjacent_top_and_bottom_wires() {
    let main = "labcraft 1\n\nfn main(a: f64, b: f64) -> (r: i64) {\n    r = g(a, b)\n}\n";
    for side in ["top", "bottom"] {
        let other = format!(
            "labcraft 1\n\nfn g(x: f64, y: f64) -> (n: i64) {{\n    n = 0\n}}\n\nterminals {{\n    top 5\n    {side} 2 x\n    {side} 3 y\n}}\n"
        );
        let (checked, names) = checked(&[("main.lcf", main), ("g.lcf", &other)]);
        let file = index_of(&checked, "main.lcf");
        let Drawn::Drawing(drawing) = draw(&checked, file, &names, &ViewState::default(), &DiagramLimits::default()) else { panic!() };
        let placed = drawing.placed.iter().position(|p| p.name == "r").expect("call node r");
        let block = &drawing.placed[placed];
        let edge = if side == "top" { block.y } else { block.y + block.height };
        let mut overlay = crate::Overlay::default();
        let mut columns = Vec::new();
        for (index, group) in drawing.groups.iter().enumerate() {
            if let Some(wire) = &group.wire {
                for (_, points) in &wire.readers {
                    if let Some(&(x, y)) = points.last()
                        && (y - edge).abs() <= crate::style::terminal()
                        && (block.x..=block.x + block.width).contains(&x)
                    {
                        columns.push(x);
                        overlay.wires.insert(index, crate::Valued { text: "12345.0".to_owned(), error: false, title: "12345.0".to_owned() });
                    }
                }
            }
        }
        columns.sort_unstable();
        assert_eq!(columns, [block.x + 1600, block.x + 2400], "side={side}");
        let boxes = crate::input_boxes(&drawing, &overlay, placed);
        assert_eq!(boxes.len(), 2, "side={side}");
        for (_, (left, _, right, _)) in &boxes {
            assert!(columns.iter().all(|x| x < left || x > right), "bubble covers an adjacent wire on {side}");
        }
        assert!(boxes[0].1.2 < boxes[1].1.0, "bubbles overlap on {side}");
    }
}

/// The size of the call to `g` with `terminals` added to it, under a band, whatever `check` says of the section.
fn g_banded(terminals: &str) -> crate::size::Sized {
    call_sized(G, "r = g(v)", terminals, Some("dev"), false)
}

/// The rectangle of the band of a block, if it has one: its top and its height.
fn band_rect(sized: &crate::size::Sized) -> Option<(i64, i64)> {
    sized.shapes.iter().find_map(|shape| match shape {
        Shape::Rect { y, height, paint, .. } if paint.fill_token() == Some("band.fill") => Some((*y, *height)),
        _ => None,
    })
}

#[test]
fn a_side_of_one_place_gives_a_block_of_16() {
    // Spec 11.2: `top 1` and `left 1`, (1 + 1) × 8 = 16 each way; the input and the output on the one place, 8 down.
    let sized = g_sized("\nterminals {\n    top 1\n    left 1\n}\n");
    assert_eq!((sized.width, sized.height), (1600, 1600));
    assert_eq!((sized.inputs, sized.outputs), (vec![(0, 800)], vec![(1600, 800)]));
    // `top 2`, `left 2`: 24 × 24; `a` on the first place, the `err` pair on the last (notation 3.2).
    let sized = h_sized("\nterminals {\n    top 2\n    left 2\n}\n");
    assert_eq!((sized.width, sized.height), (2400, 2400));
    assert_eq!(sized.inputs, [(0, 800), (0, 1600)]);
    assert_eq!(sized.outputs, [(2400, 800), (2400, 1600)]);
    // Two lines on `left 1` grow it by two places, as any side that does not hold its terminals: 3 places, 32 high.
    assert_eq!(h_sized("\nterminals {\n    left 1\n}\n").height, 3200);
}

#[test]
fn a_left_side_of_no_place_holds_a_block_of_top_terminals() {
    // Spec 11.2: `top 3`, `left 0`, both terminals on the top: (3 + 1) × 8 = 32 wide, (0 + 1) × 8 = 8 high, `x` on place
    // 2 (16) and `n` on place 3 (24), on the top edge.
    let sized = g_sized("\nterminals {\n    top 3\n    left 0\n    top 2 x\n    top 3 n\n}\n");
    assert_eq!((sized.width, sized.height), (3200, 800));
    assert_eq!((sized.inputs, sized.outputs), (vec![(1600, 0)], vec![(2400, 0)]));
    // Without the lines, its one line of terminals has no place: it grows by two places, 24 high, `x` and `n` on place 1.
    let sized = g_sized("\nterminals {\n    left 0\n}\n");
    assert_eq!(sized.height, 2400);
    assert_eq!((sized.inputs, sized.outputs), (vec![(0, 800)], vec![(4000, 800)]));
}

#[test]
fn a_size_outside_1_to_64_is_drawn_at_the_nearest_bound() {
    // `top 0` is drawn as `top 1`, `left 99` as `left 64`: 16 wide, (64 + 1) × 8 = 520 high.
    let sized = g_banded("\nterminals {\n    top 0\n    left 99\n}\n");
    assert_eq!((sized.width, sized.height), (1600, 52000));
}

#[test]
fn a_narrow_or_low_block_cuts_its_band_and_its_name_to_it() {
    let texts = |sized: &crate::size::Sized, token: &str| -> Vec<i64> {
        sized
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { width, runs, .. } if runs.iter().any(|run| run.token == token) => Some(*width),
                _ => None,
            })
            .collect()
    };
    // A band of 11 letters, cut to 40 by the graph, is cut again to a block of 16: what it shows is no wider than it.
    let sized = call_sized(G, "r = g(v)", "\nterminals {\n    top 1\n    left 1\n}\n", Some("development"), true);
    let band = texts(&sized, "band.text");
    assert!(band.len() == 1 && band.iter().all(|width| *width <= 1600), "{band:?}");
    // 8 high holds no line of the name, 10.48 high (notation 3.2): it is left out; 16 holds one.
    assert!(texts(&g_sized("\nterminals {\n    top 3\n    left 0\n    top 2 x\n    top 3 n\n}\n"), "node.title").is_empty());
    assert_eq!(texts(&g_sized("\nterminals {\n    top 3\n    left 1\n}\n"), "node.title").len(), 1);
    // `gh_ij` would take two lines, `gh` and `ij`; 24 × 16 holds one, so it is cut on one.
    let callee = "fn gh_ij(x: f64) -> (n: i64) {\n    n = 1\n}\n";
    let sized = call_sized(callee, "r = gh_ij(v)", "\nterminals {\n    top 2\n    left 1\n}\n", None, true);
    let lines: Vec<String> = sized
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { runs, .. } if runs.iter().all(|run| run.token == "node.title") => Some(runs.iter().map(|run| run.text.as_str()).collect()),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 1, "{lines:?}");
}

#[test]
fn a_block_too_low_for_its_band_draws_it_above() {
    // Notation 3.2: 16 high is lower than twice the band of 12, which goes above, 12 high from -12.
    assert_eq!(band_rect(&g_banded("\nterminals {\n    left 1\n}\n")).map(|rect| rect.0), Some(-1200));
    // 24 high keeps it inside, at the top.
    assert_eq!(band_rect(&g_banded("\nterminals {\n    left 2\n}\n")), Some((0, 1200)));
    // `band hidden` stays hidden; a top side keeps it inside.
    assert_eq!(band_rect(&g_banded("\nterminals {\n    left 1\n    band hidden\n}\n")), None);
    assert_eq!(band_rect(&g_banded("\nterminals {\n    top 3\n    left 1\n    top 2 x\n}\n")).map(|rect| rect.0), Some(0));
}

#[test]
fn the_label_of_a_block_with_a_top_side_goes_below_it() {
    let labelled = |terminals: &str| block_sized(G, "#lab: r = g(v)", terminals);
    // Notation 3.2: the label is above a block, and below it when a terminal is on its top side.
    let plain = labelled("");
    assert!(plain.above > 0 && plain.below == 0, "{} {}", plain.above, plain.below);
    let top = labelled("\nterminals {\n    top 3 x\n}\n");
    // Above it, only the lane of the wire of `x`, its one terminal off its default side (spec 11.2): one wire gap.
    assert!(top.below > 0 && top.above == crate::style::wire_gap(), "{} {}", top.above, top.below);
}

#[test]
fn each_terminal_off_its_side_has_its_own_lane_above_the_block() {
    // `a` on the top, the output `n` on the left 1, the input `err` on the right 2, whose pair takes the facing place, left 2
    // (11.2). The outputs take the lanes first (n, err), then the inputs (a, err), 8 apart, and the node reserves them above
    // its block (notation 2.2: two wires never share a segment).
    let sized = block_sized(
        H,
        "r, e2 = h(v, e)",
        "
terminals {
    top 3 a
    left 1 n
    right 2 input err
}
",
    );
    let gap = crate::style::wire_gap();
    use labcraft_graph::BlockSide::{Left, Right, Top};
    // Beside its side, each wire one gap further out than the one before it on that side: n then err on the left.
    assert_eq!(sized.lanes.1, [Some((Left, 0, gap)), Some((Left, gap, 2 * gap))]);
    assert_eq!(sized.lanes.0, [Some((Top, 2 * gap, 0)), Some((Right, 3 * gap, gap))]);
    assert!(sized.above >= 4 * gap, "{}", sized.above);
}

// The bottom side (spec 11.2, notation 3.2, #254). Worked out by hand: `g(x) -> (n)` is 40 × 40 with 4 places on each
// side; `h(a, err) -> (n, err)` has `a` and `n` on place 1 (8) and the `err` pair on the last place, 4 (32).

/// The chevrons of a block, in `ink.muted`: the marks of direction (notation 3.2).
fn chevrons(sized: &crate::size::Sized) -> Vec<Vec<(i64, i64)>> {
    sized
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Poly { points, closed: false, paint } if paint.stroke_token() == Some("ink.muted") => Some(points.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_terminal_moved_to_the_bottom_is_drawn_there() {
    // `bottom 3 x`: 3 × 8 = 24 from the left, on the bottom edge, 40 down.
    let sized = g_sized("\nterminals {\n    bottom 3 x\n}\n");
    assert_eq!((sized.inputs, sized.outputs), (vec![(2400, 4000)], vec![(4000, 800)]));
    assert!(!sized.top_side);
    // Place 1 of the bottom side is free: 8 from the left. `top 5` gives the bottom 5 places: the last is 40.
    assert_eq!(g_sized("\nterminals {\n    bottom 1 x\n}\n").inputs, [(800, 4000)]);
    assert_eq!(g_sized("\nterminals {\n    top 5\n    bottom last x\n}\n").inputs, [(4000, 4000)]);
    // An output on the bottom.
    assert_eq!(g_sized("\nterminals {\n    bottom 2 n\n}\n").outputs, [(1600, 4000)]);
}

/// Notation 3.2, 4.1 (#535): a terminal of the top or the bottom side is turned a quarter, its shape pointing the way its
/// data go, into the block for an input. The chevron of an error input points right on the left side, its tip half a
/// terminal (3) right of its centre; on the top side its tip is 3 below its centre, on the bottom side 3 above.
#[test]
fn a_terminal_of_the_top_or_the_bottom_side_points_into_the_block() {
    const Q: &str = "fn q(x: error) -> (n: i64) {\n    n = 1\n}\n";
    let tips = |terminals: &str| -> (Vec<(i64, i64)>, (i64, i64)) {
        let sized = block_sized(Q, "r = q(e)", terminals);
        let polys = sized
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Poly { points, closed: true, .. } if points.len() == 4 => Some(points.clone()),
                _ => None,
            })
            .flatten()
            .collect();
        (polys, sized.inputs[0])
    };
    let (points, (x, y)) = tips("");
    assert!(points.contains(&(x + 300, y)), "{points:?}");
    let (points, (x, y)) = tips("\nterminals {\n    top 2 x\n}\n");
    assert!(points.contains(&(x, y + 300)) && !points.contains(&(x + 300, y)), "{points:?}");
    let (points, (x, y)) = tips("\nterminals {\n    bottom 2 x\n}\n");
    assert!(points.contains(&(x, y - 300)) && !points.contains(&(x + 300, y)), "{points:?}");
}

/// Notation 3.2 (#535): a constant of the top side has its right end on its terminal, half its height (6) past it, about
/// its line; the one on its right steps outward, above the first, so that no line crosses a box: the first 8 above the
/// edge, 12 high, the second 4 past it, at 24.
#[test]
fn the_pills_of_the_top_side_end_on_their_terminals_and_step_up_to_the_right() {
    const P: &str = "fn p(a: f64, b: f64) -> (n: i64) {\n    n = 1\n}\n";
    let sized = block_sized(P, "r = p(1.5, 2.5)", "\nterminals {\n    top 4\n    top 2 a\n    top 3 b\n}\n");
    assert_eq!(sized.inputs, [(1600, 0), (2400, 0)]);
    let ends = sized.constants.iter().flatten().map(|(x, y, width, height)| (x + width, *y, y + height));
    assert_eq!(ends.collect::<Vec<_>>(), [(1600 + 600, -2000, -800), (2400 + 600, -3600, -2400)]);
}

/// Notation 3.2 (#535): a call that makes terminals of its own grows past its section by one place per terminal, not
/// two: `concat` of three values on `left 1` takes three places, (3 + 1) × 8 = 32 high, where another function would
/// take five (48).
#[test]
fn a_variadic_call_on_one_place_grows_by_one_place_per_value() {
    const V: &str = "fn v(parts: f64...) -> (n: i64) {\n    n = 1\n}\n";
    let sized = block_sized(V, "r = v(v, v, v)", "\nterminals {\n    left 1\n    right 1 n\n}\n");
    assert_eq!(sized.height, 3200);
    assert_eq!(sized.inputs, [(0, 800), (0, 1600), (0, 2400)]);
}

/// Spec A.2, notation 3.2 (#535): `string.concat` and `errors.merge` are drawn by their files, the ordinary block 40 wide
/// with their icon, one place per value: 16 high for one, 32 for three; `string.split` is 40 × 40.
#[test]
fn the_primitives_of_string_and_errors_have_their_blocks() {
    let source = "labcraft 1\n\nuse string\nuse errors\n\nfn main(a: string, e: error) -> (t1: string, t3: string, m: error, p: [string]) {\n    t1 = string.concat(a)\n    t3 = string.concat(a, a, a)\n    m = errors.merge(e)\n    p = string.split(a, \",\")\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let placed = placed_of(&checked, &names, "main.lcf");
    assert_eq!((placed["t1"].width, placed["t1"].height), (4000, 1600));
    assert_eq!((placed["t3"].width, placed["t3"].height), (4000, 3200));
    assert_eq!((placed["m"].width, placed["m"].height), (4000, 1600));
    assert_eq!((placed["p"].width, placed["p"].height), (4000, 4000));
    use labcraft_check::primitives::PrimitiveLibrary;
    for (library, name) in [(PrimitiveLibrary::String, "concat"), (PrimitiveLibrary::Errors, "merge")] {
        assert!(labcraft_check::primitive_blocks::icon(library, name).is_some(), "{name}");
    }
}

/// Spec A.2, notation 3.2 (0.8.0): the primitives of `array` and `time` are drawn by their files, the ordinary block of
/// 40 × 40 with no band; the array goes straight through on the first line, at 8; `array.concat` has one place per value,
/// 16 high for one, 32 for three. Every primitive of the two libraries has its block and its icon.
#[test]
fn the_primitives_of_array_and_time_have_their_blocks() {
    use labcraft_check::primitives::{PRIMITIVES, PrimitiveLibrary};
    let source = "labcraft 1\n\nuse array\nuse time\n\nfn main(a: [f64], x: f64) -> (c1: [f64], c3: [f64], p: [f64], n: i32, t: timestamp) {\n    c1 = array.concat(a)\n    c3 = array.concat(a, a, a)\n    p = array.push(a, x)\n    n = array.len(a)\n    t, _ = time.now()\n}\n";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let placed = placed_of(&checked, &names, "main.lcf");
    let size = |key: &str| (placed[key].width, placed[key].height);
    assert_eq!((size("c1"), size("c3")), ((4000, 1600), (4000, 3200)));
    assert_eq!((size("p"), size("n"), size("t")), ((4000, 4000), (4000, 4000), (4000, 4000)));
    let graph = graph(&checked, &names, "main.lcf");
    let push = graph.nodes.iter().find(|node| node.key == "p").unwrap();
    assert!(matches!(&push.kind, Kind::Call { library: None, .. }));
    let sized = Sizer::new(false).size(push, None, None);
    assert_eq!((sized.inputs[0], sized.outputs[0]), ((0, 800), (4000, 800)));
    // The value of `time.now` on the first place, so that its wire goes straight to the first input of `time.elapsed`.
    let now = graph.nodes.iter().find(|node| node.key == "t").unwrap();
    // Its `err` on the last place of each side, 32.
    let sized = Sizer::new(false).size(now, None, None);
    assert_eq!((sized.inputs, sized.outputs), (vec![(0, 3200)], vec![(4000, 800), (4000, 3200)]));
    // `always`, with no `▴` over the name that its icon writes; `queue.close` has its own.
    let marked = |source: &str| {
        let (checked, names) = self::checked(&[("main.lcf", source)]);
        let graph = self::graph(&checked, &names, "main.lcf");
        let node = graph.nodes.iter().find(|node| node.always).unwrap();
        let sized = Sizer::new(false).size(node, None, None);
        sized.shapes.iter().any(|shape| matches!(shape, Shape::Text { runs, .. } if runs.iter().any(|run| run.text == "\u{25B4}")))
    };
    assert!(!marked(source));
    assert!(marked("labcraft 1\n\nuse queue\n\nfn main(q: queue<f64>) -> (err: error) {\n    err = queue.close(q)\n}\n"));
    for primitive in PRIMITIVES.iter().filter(|primitive| matches!(primitive.library, PrimitiveLibrary::Array | PrimitiveLibrary::Time)) {
        assert!(labcraft_check::primitive_blocks::block(primitive.library, primitive.name).is_some(), "{}", primitive.name);
        assert!(labcraft_check::primitive_blocks::icon(primitive.library, primitive.name).is_some(), "{}", primitive.name);
    }
}

#[test]
fn a_pair_named_alone_on_the_bottom_moves_its_output_alone() {
    // `bottom 3 err`: the output on the bottom, 24; the input keeps the last place of the left side, 32.
    let sized = h_sized("\nterminals {\n    bottom 3 err\n}\n");
    assert_eq!(sized.inputs, [(0, 800), (0, 3200)]);
    assert_eq!(sized.outputs, [(4000, 800), (2400, 4000)]);
    // With `top 3 err` too, and `left 1`: 40 × 16, the error chain runs down the block, `a` and `n` on the one place.
    let sized = h_sized("\nterminals {\n    left 1\n    top 3 err\n    bottom 3 err\n}\n");
    assert_eq!((sized.width, sized.height), (4000, 1600));
    assert_eq!(sized.inputs, [(0, 800), (2400, 0)]);
    assert_eq!(sized.outputs, [(4000, 800), (2400, 1600)]);
}

#[test]
fn an_input_on_the_bottom_carries_a_mark_and_an_output_none() {
    // The mark points up into the block, 4 outside the terminal: its tip 3 + 4 - 1.5 = 5.5 below the edge.
    let input = chevrons(&g_sized("\nterminals {\n    bottom 3 x\n}\n"));
    assert_eq!(input, [vec![(2150, 4850), (2400, 4550), (2650, 4850)]]);
    assert!(chevrons(&g_sized("\nterminals {\n    bottom 3 n\n}\n")).is_empty());
}

#[test]
fn the_label_of_a_block_with_a_bottom_side_goes_above_it_or_below_its_lanes() {
    let label = |sized: &crate::size::Sized| {
        sized
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Text { x, y, runs, .. } if runs.iter().any(|run| run.text == "#lab:") => Some((*x, *y)),
                _ => None,
            })
            .unwrap()
    };
    // The bottom side alone: above, as a block without a section.
    let bottom = block_sized(G, "#lab: r = g(v)", "\nterminals {\n    bottom 3 x\n}\n");
    let plain = block_sized(G, "#lab: r = g(v)", "");
    assert!(label(&bottom).1 < 0, "{:?}", label(&bottom));
    assert_eq!(label(&bottom), label(&plain));
    // Both sides: below, as with a top side alone, 4 under the lane of `err` on the bottom: the block 16 high, the lane
    // one wire gap under it, the label's line centred 4 under that, its baseline half a cap height below its middle.
    let both = block_sized(H, "#lab: r, e2 = h(v, err: e)", "\nterminals {\n    left 1\n    top 3 err\n    bottom 3 err\n}\n");
    let (gap, size) = (crate::style::wire_gap(), crate::size::medium());
    let line = crate::size::line_height(size);
    let cap = labcraft_types::text::scale(u64::from(labcraft_types::text::CAP_HEIGHT), size).unwrap();
    assert_eq!(label(&both), (0, 1600 + gap + 400 + line / 2 + (cap + 1) / 2));
    assert_eq!(both.below, gap + 400 + line);
    // The lane of `err` stays one wire gap under the block, above the label: its wire never crosses it (notation 2.2).
    assert_eq!(both.lanes.1[1], Some((labcraft_graph::BlockSide::Bottom, 0, 0)));
    assert_eq!(both.lane_level(labcraft_graph::BlockSide::Bottom, 0, 0), 1600 + gap);
}

#[test]
fn a_wire_to_the_bottom_side_has_its_lane_below_the_block() {
    use labcraft_graph::BlockSide::Bottom;
    let gap = crate::style::wire_gap();
    // `x` is wired: one lane below, the first; the node reserves it under the block.
    let sized = g_sized("\nterminals {\n    bottom 3 x\n}\n");
    assert_eq!(sized.lanes.0, [Some((Bottom, 0, 0))]);
    assert_eq!(sized.lanes.1, [None]);
    assert_eq!(sized.below, gap);
    assert_eq!(sized.above, 0);
}

#[test]
fn a_constant_on_the_bottom_side_is_a_pill_10_below_the_edge() {
    // `g(1.0)`: the box from 40 + 10 = 50 down, 12 high; the node reserves it below, then the lane that a terminal off its
    // default side keeps, as on the top side, a wire or not: 10 + 12 + 8 = 30, to the grid 32.
    let sized = block_sized(G, "r = g(1.0)", "\nterminals {\n    bottom 3 x\n}\n");
    assert_eq!(sized.constants[0].map(|(_, y, _, height)| (y, height)), Some((5000, 1200)));
    assert_eq!(sized.below, 3200);
}

#[test]
fn the_always_mark_keeps_clear_of_the_bottom_side() {
    use labcraft_graph::BlockSide::{Bottom, Left};
    let places = |top: u32, bottom: &[u32]| crate::block::Places {
        top,
        left: 2,
        inputs: bottom.iter().map(|place| (Bottom, *place)).chain([(Left, 1)]).collect(),
        outputs: Vec::new(),
        held: Vec::new(),
    };
    // Without a bottom side, at the centre of a block of 48.
    assert_eq!(crate::size::always_place(&places(5, &[]), 4800), (2400, 0));
    // Place 3, the centre, taken: places 2 and 4 are as near, the left one wins.
    assert_eq!(crate::size::always_place(&places(5, &[3]), 4800), (1600, 0));
    // Every place taken: at the centre, 4 higher.
    assert_eq!(crate::size::always_place(&places(1, &[1]), 1600), (800, 400));
}

#[test]
fn the_name_of_an_always_node_gives_way_to_a_raised_mark_it_would_meet() {
    // `top 1`, `left 1`, `bottom 1 x`: 16 × 16, its one bottom place taken, so the `▴` rises 4. Its line then starts at
    // 16 - 8 - 5.82 - 4 = -1.82, above the top edge: no room is left above it for a line of the name, which it never
    // meets (notation 3.2).
    let callee = format!("labcraft 1\n\n{G}\nterminals {{\n    top 1\n    left 1\n    bottom 1 x\n}}\n");
    let main = "labcraft 1\n\nfn main(v: f64) -> (r: i64) {\n    r = g(v)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("g.lcf", &callee)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let mut node = graph.nodes.iter().find(|node| matches!(node.kind, Kind::Call { .. })).unwrap().clone();
    node.always = true;
    let sized = Sizer::new(false).size(&node, None, None);
    assert_eq!((sized.width, sized.height), (1600, 1600));
    let title = |run: &crate::shape::Run| run.token == "node.title" && run.text != "▴";
    let named = sized.shapes.iter().any(|shape| matches!(shape, Shape::Text { runs, .. } if runs.iter().all(title)));
    assert!(!named, "{:?}", sized.shapes);
}

#[test]
fn a_wire_reaches_the_bottom_side_from_below() {
    let callee = "labcraft 1\n\nfn g(x: f64) -> (n: i64) {\n    n = 1\n}\n\nterminals {\n    bottom 3 x\n}\n";
    let main = "labcraft 1\n\nfn main(v: f64) -> (r: i64) {\n    r = g(v)\n}\n";
    let drawing = drawing_with(&[("main.lcf", main), ("g.lcf", callee)]);
    let node = drawing.placed.iter().find(|placed| placed.width == 4000 && placed.height == 4000).unwrap();
    let path = reader_paths(&drawing, "v").into_iter().next().unwrap();
    let (last, before) = (path[path.len() - 1], path[path.len() - 2]);
    // It ends on the terminal, coming up a vertical from below the block.
    assert_eq!(last, (node.x + 2400, node.y + 4000));
    assert_eq!(before.0, last.0);
    assert!(before.1 > last.1, "{path:?}");
}

/// #568 (notation 3.2, 3.3): the pill of a wire to the top or the bottom side lies where a constant's would, in the middle of
/// the block, 20 from its left edge, when its side has no other terminal, half a pill (7) past the last vertical of the wire
/// at least: above the block, its bottom 8 over the
/// edge, or below it, its top 10 under the edge. The wire comes to it from past the pill, 8 beyond it at least.
#[test]
fn the_pill_of_a_wire_to_the_top_or_the_bottom_side_is_on_its_last_vertical() {
    let ty = "labcraft 1\n\ntype R = struct { low: f64 }\n";
    let main = "labcraft 1\n\nfn main(r: R) -> (n: i64) {\n    n = g(r.low)\n}\n";
    for side in ["top", "bottom"] {
        let callee = format!("labcraft 1\n\n{G}\nterminals {{\n    {side} 3 x\n}}\n");
        let drawing = drawing_with(&[("main.lcf", main), ("g.lcf", &callee), ("R.lct", ty)]);
        let node = drawing.placed.iter().find(|placed| placed.width == 4000 && placed.height == 4000).unwrap();
        let path = reader_paths(&drawing, "r").into_iter().next().unwrap();
        let (last, before) = (path[path.len() - 1], path[path.len() - 2]);
        // `x` on place 3, 24 from the left; the wire ends there, on a vertical.
        let x = node.x + 2400;
        assert_eq!(last.0, x, "{side}: {path:?}");
        assert_eq!(before.0, x, "{side}: {path:?}");
        let pill = wire_of(&drawing, "r")
            .shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Rect { x, y, width, height, paint, .. } if paint.fill_token() == Some("pill.fill") => Some((*x, *y, *width, *height)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{side}: no pill"));
        let (start, top, width, height) = pill;
        assert_eq!(height, crate::style::pill_height(), "{side}");
        assert!((2 * start + width - 2 * (node.x + 2000)).abs() <= 1, "{side}: {pill:?}");
        assert!(start + 700 <= x && x + 700 <= start + width, "{side}: {pill:?}");
        if side == "top" {
            assert_eq!(top + height, node.y - 800, "{side}: {pill:?}");
            assert!(before.1 <= top - 800, "{side}: {path:?} {pill:?}");
        } else {
            assert_eq!(top, node.y + 4000 + 1000, "{side}: {pill:?}");
            assert!(before.1 >= top + height + 800, "{side}: {path:?} {pill:?}");
        }
    }
}

/// #568 (notation 3.2, 3.3): the pill of a wire steps outward past the pill of a neighbour on its left as a constant does,
/// and draws no lead: its wire comes down through it. `a` on place 2 holds `1.5`, its box 8 above the edge, 12 high; the
/// pill of `b`, on place 3, 14 high, steps 4 past it: its bottom 8 + 12 + 4 = 24 above the edge, its top 38.
#[test]
fn the_pill_of_a_wire_on_the_top_side_steps_past_a_neighbour() {
    const P: &str = "fn p(a: f64, b: f64) -> (n: i64) {\n    n = 1\n}\n";
    let ty = "labcraft 1\n\ntype R = struct { low: f64 }\n";
    let main = "labcraft 1\n\nfn main(r: R) -> (n: i64) {\n    n = p(1.5, r.low)\n}\n";
    let callee = format!("labcraft 1\n\n{P}\nterminals {{\n    top 4\n    top 2 a\n    top 3 b\n}}\n");
    let files = [("main.lcf", main), ("p.lcf", callee.as_str()), ("R.lct", ty)];
    // The block draws the box of `1.5` and its line (`Poly` open), the only one: the pill of the wire has none.
    let (checked, names) = checked(&files);
    let graph = graph(&checked, &names, "main.lcf");
    let call = graph.nodes.iter().find(|node| matches!(node.kind, Kind::Call { .. })).unwrap();
    let sized = Sizer::new(false).size(call, None, None);
    let lines = sized.shapes.iter().filter_map(|shape| match shape {
        Shape::Poly { points, closed: false, .. } => Some(points.clone()),
        _ => None,
    });
    assert_eq!(lines.collect::<Vec<_>>(), [[(1600, -800), (1600, -300)]]);
    let drawing = drawing_with(&files);
    let node = drawing.placed.iter().find(|placed| placed.width == 4000).unwrap();
    let pill = wire_of(&drawing, "r")
        .shapes
        .iter()
        .find_map(|shape| match shape {
            Shape::Rect { x, y, width, height, paint, .. } if paint.fill_token() == Some("pill.fill") => Some((*x, *y, *width, *height)),
            _ => None,
        })
        .unwrap();
    assert_eq!((pill.0 + pill.2, pill.1, pill.1 + pill.3), (node.x + 2400 + 700, node.y - 3800, node.y - 2400));
    let path = reader_paths(&drawing, "r").into_iter().next().unwrap();
    let before = path[path.len() - 2];
    assert_eq!(before.0, node.x + 2400, "{path:?}");
    assert!(before.1 <= node.y - 3800 - 800, "{path:?}");
}

/// The pills of wire `r` in a drawing, by their left end, top, width and height.
fn wire_pills(drawing: &crate::Drawing) -> Vec<(i64, i64, i64, i64)> {
    wire_of(drawing, "r")
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect { x, y, width, height, paint, .. } if paint.fill_token() == Some("pill.fill") => Some((*x, *y, *width, *height)),
            _ => None,
        })
        .collect()
}

/// #680 (notation 3.2, 3.3): the pill of a wire to an input on the right side is the mirror of the left side's, outside
/// the block, on the last horizontal of the wire: its left end 8 right of the terminal, which reaches 3 out of the block,
/// so 11 right of the edge. `.low` is 4 cells of 6.02 at 10, 24.08, with 4 inside on each side: 32.08 wide, 14 high,
/// about the line of `x`, place 1, 8 below the top. The wire comes down past it, 8 beyond it: 40 + 11 + 32.08 + 8 = 91.08
/// from the left of the block, then into the terminal.
#[test]
fn the_pill_of_a_wire_to_the_right_side_is_right_of_its_terminal() {
    let ty = "labcraft 1\n\ntype R = struct { low: f64 }\n";
    let main = "labcraft 1\n\nfn main(r: R) -> (n: i64) {\n    n = g(r.low)\n}\n";
    let callee = format!("labcraft 1\n\n{G}\nterminals {{\n    right 1 x\n}}\n");
    let drawing = drawing_with(&[("main.lcf", main), ("g.lcf", &callee), ("R.lct", ty)]);
    let node = drawing.placed.iter().find(|placed| placed.width == 4000 && placed.height == 4000).unwrap();
    let pills = wire_pills(&drawing);
    assert_eq!(pills, [(node.x + 5100, node.y + 100, 3208, 1400)]);
    let path = reader_paths(&drawing, "r").into_iter().next().unwrap();
    let (last, before) = (path[path.len() - 1], path[path.len() - 2]);
    assert_eq!(last, (node.x + 4000, node.y + 800), "{path:?}");
    assert_eq!(before, (node.x + 9108, node.y + 800), "{path:?}");
}

/// #680 (notation 3.2): of two pills of wires on neighbouring lines of the right side, 8 apart, the lower one steps
/// outward, its left end 8 right of the one above, as on the left side. `.low` from 51 to 83.08 on place 1; `.high`, 5
/// cells, 30.1 and 8, 38.1 wide, from 83.08 + 8 = 91.08 to 129.18 on place 2. The wire of `a` comes down 8 past its own
/// pill, at 91.08; that of `b` past both, at 137.18, so that it crosses neither.
#[test]
fn the_pill_of_a_wire_on_the_right_side_steps_past_a_neighbour() {
    const P: &str = "fn p(a: f64, b: f64) -> (n: i64) {\n    n = 1\n}\n";
    let ty = "labcraft 1\n\ntype R = struct { low: f64, high: f64 }\n";
    let main = "labcraft 1\n\nfn main(r: R) -> (n: i64) {\n    n = p(r.low, r.high)\n}\n";
    let callee = format!("labcraft 1\n\n{P}\nterminals {{\n    right 1 a\n    right 2 b\n}}\n");
    let drawing = drawing_with(&[("main.lcf", main), ("p.lcf", &callee), ("R.lct", ty)]);
    let node = drawing.placed.iter().find(|placed| placed.width == 4000 && placed.height == 4000).unwrap();
    let mut pills = wire_pills(&drawing);
    pills.sort_unstable();
    assert_eq!(pills, [(node.x + 5100, node.y + 100, 3208, 1400), (node.x + 9108, node.y + 900, 3810, 1400)]);
    let mut paths = reader_paths(&drawing, "r");
    paths.sort_by_key(|path| path[path.len() - 1].1);
    let ends: Vec<((i64, i64), (i64, i64))> = paths.iter().map(|path| (path[path.len() - 2], path[path.len() - 1])).collect();
    assert_eq!(
        ends,
        [((node.x + 9108, node.y + 800), (node.x + 4000, node.y + 800)), ((node.x + 13718, node.y + 1600), (node.x + 4000, node.y + 1600))]
    );
}

/// The lines of a block that end on its right edge: the leads of the constants of the right side.
fn right_leads(sized: &crate::size::Sized) -> Vec<&Vec<(i64, i64)>> {
    sized
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Poly { points, closed: false, .. } if points.last().is_some_and(|&(x, _)| x == 4300) => Some(points),
            _ => None,
        })
        .collect()
}

/// #719 (notation 3.2): of two constants on neighbouring inputs of the right side, 8 apart, the lower one steps outward,
/// its left end 8 right of the one above, the mirror of the left side. A number of 3 cells at 10, 18.06, 6 in its round
/// end and 4 on its right: 28.06 wide, 12 high. `1.5` from 40 + 3 + 8 = 51 to 79.06, about place 1, 8 below the top, so
/// from 2 to 14; `2.5`, about place 2, from 10 to 22, would overlap it: from 79.06 + 8 = 87.06 to 115.12. Each has its
/// line to its terminal, 3 out of the edge.
#[test]
fn a_constant_on_the_right_side_steps_past_a_neighbour() {
    const P: &str = "fn p(a: f64, b: f64) -> (n: i64) {\n    n = 1\n}\n";
    let sized = block_sized(P, "r = p(1.5, 2.5)", "\nterminals {\n    right 1 a\n    right 2 b\n}\n");
    assert_eq!(sized.constants, [Some((5100, 200, 2806, 1200)), Some((8706, 1000, 2806, 1200))]);
    assert_eq!(sized.right, 7512);
    assert_eq!(right_leads(&sized), [&vec![(5100, 800), (4300, 800)], &vec![(8706, 1600), (4300, 1600)]]);
}

/// #719 (notation 3.2): the pill of a wire above a constant on the right side keeps its place, 8 right of its terminal,
/// and the constant below steps outward past it, as on the left side. `.low` from 51 to 83.08, 14 high about place 1, so
/// from 1 to 15; `2.5` about place 2, from 10 to 22, would overlap it: from 83.08 + 8 = 91.08 to 119.14. The wire comes
/// down 8 past its own pill, at 91.08, to place 1.
#[test]
fn a_constant_on_the_right_side_steps_past_the_pill_of_a_wire_above() {
    const P: &str = "fn p(a: f64, b: f64) -> (n: i64) {\n    n = 1\n}\n";
    let ty = "labcraft 1\n\ntype R = struct { low: f64 }\n";
    let main = "labcraft 1\n\nfn main(r: R) -> (n: i64) {\n    n = p(r.low, 2.5)\n}\n";
    let callee = format!("labcraft 1\n\n{P}\nterminals {{\n    right 1 a\n    right 2 b\n}}\n");
    let files = [("main.lcf", main), ("p.lcf", callee.as_str()), ("R.lct", ty)];
    let (checked, names) = checked(&files);
    let graph = graph(&checked, &names, "main.lcf");
    let call = graph.nodes.iter().find(|node| matches!(node.kind, Kind::Call { .. })).unwrap();
    let sized = Sizer::new(false).size(call, None, None);
    assert_eq!(sized.reaches, [vec![(-1100, 0)], Vec::new()]);
    assert_eq!(sized.constants, [None, Some((9108, 1000, 2806, 1200))]);
    assert_eq!(right_leads(&sized), [&vec![(9108, 1600), (4300, 1600)]]);
    let drawing = drawing_with(&files);
    let node = drawing.placed.iter().find(|placed| placed.width == 4000 && placed.height == 4000).unwrap();
    assert_eq!(wire_pills(&drawing), [(node.x + 5100, node.y + 100, 3208, 1400)]);
    let path = reader_paths(&drawing, "r").into_iter().next().unwrap();
    assert_eq!(path[path.len() - 2..], [(node.x + 9108, node.y + 800), (node.x + 4000, node.y + 800)], "{path:?}");
}

/// #719 (notation 3.2): a wire that comes down beside the right side to a lower place passes the constants above it too,
/// stepped or not. `.low` from 51 to 83.08 on place 1, `2.5` stepped past it, from 91.08 to 119.14, on place 2; the wire
/// of `v`, to place 4, comes down 8 past the farther of them, at 127.14, clear of the constant.
#[test]
fn a_wire_beside_the_right_side_comes_down_past_a_stepped_constant() {
    const P: &str = "fn p(a: f64, b: f64, c: f64, d: f64) -> (n: i64) {\n    n = 1\n}\n";
    let ty = "labcraft 1\n\ntype R = struct { low: f64 }\n";
    let main = "labcraft 1\n\nfn main(r: R, v: f64) -> (n: i64) {\n    n = p(r.low, 2.5, 1.0, v)\n}\n";
    let callee = format!("labcraft 1\n\n{P}\nterminals {{\n    right 1 a\n    right 2 b\n    right 4 d\n}}\n");
    let drawing = drawing_with(&[("main.lcf", main), ("p.lcf", &callee), ("R.lct", ty)]);
    let node = drawing.placed.iter().find(|placed| placed.width == 4000 && placed.height == 4000).unwrap();
    let path = reader_paths(&drawing, "v").into_iter().next().unwrap();
    assert_eq!(path[path.len() - 2..], [(node.x + 12714, node.y + 3200), (node.x + 4000, node.y + 3200)], "{path:?}");
}

// The outline of a block (spec 11.4). `g(x) -> (n)`: 40 × 40, `x` on the left at 8, `n` on the right at 8. Worked out by
// hand from 11.4: a piece moves where a terminal starts and how far the block reaches.

/// The size of a call, and the points of the outlines that its sizer drew.
type Outlined = (crate::size::Sized, Vec<Vec<(i64, i64)>>);

/// The size of the call of `main` to `g`, with `sections` added to `g`, and the outlines that the sizer drew.
fn g_outlined(sections: &str) -> Outlined {
    let main = "fn main(v: f64, e: error) -> (r: i64, err: error) {\n    r = g(v)\n    err = e\n}\n";
    calls_outlined(main, "g.lcf", &format!("{G}{sections}")).swap_remove(0)
}

/// The same for each call of `main` to the function of `file`, all by one sizer.
fn calls_outlined(main: &str, file: &str, callee: &str) -> Vec<Outlined> {
    let (main, callee) = (format!("labcraft 1\n\n{main}"), format!("labcraft 1\n\n{callee}"));
    let (checked, names) = checked(&[("main.lcf", &main), (file, &callee)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let sizer = Sizer::new(false);
    let calls = graph.nodes.iter().filter(|node| matches!(node.kind, Kind::Call { .. }));
    let sized: Vec<crate::size::Sized> = calls.map(|node| sizer.size(node, None, None)).collect();
    let outlines = sizer.take_outlines();
    sized.into_iter().map(|sized| (sized, outlines.clone())).collect()
}

/// The outlines that a block draws, as their points.
fn outline_polygons((sized, outlines): &Outlined) -> Vec<Vec<(i64, i64)>> {
    sized
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Outline { x, y, outline, .. } => outlines.get(*outline).map(|points| points.iter().map(|(px, py)| (px + x, py + y)).collect()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_block_with_an_outline_draws_it_and_its_terminals_start_on_it() {
    // Without `terminals`, the block is placed as 11.2 places it, 40 × 40; a pin of 4 at `n`, a notch of 4 at `x`.
    let drawn = g_outlined(
        "\noutline {\n    path (0, 0) (w, 0) (w, h) (0, h)\n    left terminal { path (0, -4) (-4, 0) (0, 4) }\n    right terminal { path (0, -2) (4, -2) (4, 2) (0, 2) }\n}\n",
    );
    assert_eq!((drawn.0.width, drawn.0.height), (4000, 4000));
    assert_eq!(drawn.0.inputs, [(400, 800)], "the notch: 4 inside");
    assert_eq!(drawn.0.outputs, [(4400, 800)], "the pin: 4 outside");
    assert_eq!(drawn.0.reach, (0, 400, 0, 0));
    // A pin of 6 on the bottom side (#254): `x` at its tip, 6 below the edge, and the block reaches 6 below its box.
    let pinned = g_outlined(
        "\nterminals {\n    bottom 3 x\n}\n\noutline {\n    path (0, 0) (w, 0) (w, h) (0, h)\n    bottom terminal { path (0, -3) (6, 0) (0, 3) }\n}\n",
    );
    assert_eq!(pinned.0.inputs, [(2400, 4600)]);
    assert_eq!(pinned.0.reach, (0, 0, 0, 600));
    let expected =
        vec![(0, 0), (4000, 0), (4000, 600), (4400, 600), (4400, 1000), (4000, 1000), (4000, 4000), (0, 4000), (0, 1200), (400, 800), (0, 400)];
    assert!(outline_polygons(&drawn).contains(&expected), "{:?}", outline_polygons(&drawn));
    // `template d`: the D of the primitives, its six corners rounded.
    let drawn = g_outlined("\noutline {\n    template d\n}\n");
    let polygons = outline_polygons(&drawn);
    assert_eq!(polygons.len(), 1, "{polygons:?}");
    for point in d_tangents(4000, 4000, false) {
        assert!(polygons[0].contains(&point), "{point:?}: {polygons:?}");
    }
}

#[test]
fn an_outline_that_breaks_a_guard_is_drawn_as_the_ordinary_block() {
    let drawn = g_outlined("\noutline {\n    path (8, 0) (w, 0) (w, h) (8, h)\n}\n");
    assert!(outline_polygons(&drawn).is_empty());
    assert_eq!((drawn.0.inputs, drawn.0.outputs), (vec![(0, 800)], vec![(4000, 800)]));
}

/// Spec 11.4: a name that is both an input and an output means the input, and a variadic parameter is no anchor, also at a
/// call that gives it no value (5.4), where the block has no terminal for it: the outline names no terminal, so the block
/// is the ordinary one at both calls.
#[test]
fn the_name_of_a_variadic_parameter_anchors_nothing_whatever_its_values() {
    let main = "fn main() -> (y: f64, z: f64) {\n    y = f()\n    z = f(1.0)\n}\n";
    let outlined = |output: &str| {
        let outline = format!("outline {{\n    path (0, 0) (w - 4, 0) (w, {output}) (w, h) (0, h)\n}}\n");
        calls_outlined(main, "f.lcf", &format!("fn f(x: f64...) -> ({output}: f64) {{\n    {output} = 1.0\n}}\n\n{outline}"))
    };
    let calls = outlined("x");
    assert_eq!(calls.iter().map(|call| call.0.inputs.len()).collect::<Vec<_>>(), [0, 1]);
    for call in &calls {
        assert!(outline_polygons(call).is_empty());
    }
    // An output of another name anchors at both. Without a section, each side has 4 places 8 apart, so the block is 40 × 40,
    // and its only output is on the first of the right side, at 8 (11.2): `w - 4` is 36, `(w, n)` is (40, 8).
    let calls = outlined("n");
    // Each terminal starts on its place, where the outline meets it: the value of `f(1.0)` on the left edge, at 8.
    let starts: Vec<_> = calls.iter().map(|call| (call.0.inputs.clone(), call.0.outputs.clone())).collect();
    assert_eq!(starts, [(vec![], vec![(4000, 800)]), (vec![(0, 800)], vec![(4000, 800)])]);
    for call in &calls {
        assert_eq!(outline_polygons(call), [vec![(0, 0), (3600, 0), (4000, 800), (4000, 4000), (0, 4000)]]);
    }
}

/// #691 (notation 3.2, 4.1): the `after:` terminal of a compact block is a hollow chevron on its top edge, 8 from the left
/// corner, turned a quarter as every input of the top side, so that it points down into the block: half a terminal, 3,
/// each way from its centre (8, 0), its tip at (8, 3) and its arms at (5, -3) and (11, -3). Its order wire comes down a
/// vertical onto that centre, from 8 above the block. The same where an outline cuts the corner and the edge crosses the
/// place of `after:` lower, at (8, 2): the terminal and its wire follow it there, and a label starts right of it.
#[test]
fn the_order_wire_comes_down_onto_the_after_terminal() {
    let main = "labcraft 1\n\nfn main(v: f64, e: error) -> (r: i64, err: error) {\n    r = g(v, after: e)\n    err = e\n}\n";
    for (outline, y) in [("", 0), ("\noutline {\n    path (12, 0) (w, 0) (w, h) (0, h) (0, 6)\n}\n", 200)] {
        let sized = block_sized(G, "r = g(v, after: e)", outline);
        assert_eq!(sized.order, Some((800, y)), "{outline}");
        let chevron = vec![(1100, y - 300), (800, y + 300), (500, y - 300)];
        assert!(
            sized.shapes.iter().any(|shape| matches!(shape, Shape::Poly { points, closed: false, .. } if *points == chevron)),
            "{outline}: {:?}",
            sized.shapes
        );
        let callee = format!("labcraft 1\n\n{G}{outline}");
        let drawing = drawing_with(&[("main.lcf", main), ("g.lcf", &callee)]);
        let node = drawing.placed.iter().find(|placed| placed.width == 4000 && placed.height == 4000).unwrap();
        let at = (node.x + 800, node.y + y);
        let path = reader_paths(&drawing, "e").into_iter().find(|path| path.last() == Some(&at));
        let path = path.unwrap_or_else(|| panic!("{outline}: no wire ends at {at:?}: {:?}", reader_paths(&drawing, "e")));
        // From 8 above the box of the block, whatever the height of the terminal in it (notation 2.2).
        let before = path[path.len() - 2];
        assert_eq!(before, (at.0, node.y - 800), "{outline}: {path:?}");
        // A label starts right of the terminal, past its half and the padding: 8 + 3 + 4 = 15 (notation 2.2, 3.2).
        let labelled = block_sized(G, "#l: r = g(v, after: e)", outline);
        assert!(labelled.shapes.iter().any(|shape| matches!(shape, Shape::Text { x: 1500, y, .. } if *y < 0)), "{outline}: {:?}", labelled.shapes);
    }
}

#[test]
fn the_after_terminal_starts_where_the_outline_crosses_its_place() {
    // A body whose top-left corner is cut from (0, 6) to (12, 0), clear of `v` at 8: the place of `after:`, 8 from the
    // left, crosses the cut at 6 - 6 × 8 / 12 = 2 below the top edge (11.4).
    let sized = block_sized(G, "r = g(v, after: e)", "\noutline {\n    path (12, 0) (w, 0) (w, h) (0, h) (0, 6)\n}\n");
    assert_eq!(sized.order, Some((800, 200)));
    // Without an outline, on the top edge.
    assert_eq!(block_sized(G, "r = g(v, after: e)", "").order, Some((800, 0)));
}

/// Every primitive of `core` with a glyph has its file in `libs/core`, which gives its D (spec A.1): without one, it
/// would lose its glyph and be drawn as an ordinary block. `core.call`, without a glyph, has the ordinary block of its own.
#[test]
fn every_primitive_with_a_glyph_has_its_block() {
    use labcraft_check::primitives::{PRIMITIVES, PrimitiveLibrary};
    for primitive in PRIMITIVES.iter().filter(|primitive| primitive.library == PrimitiveLibrary::Core) {
        let glyph = crate::graph::sign_of(primitive.name).is_some();
        let block = labcraft_check::primitive_blocks::block(PrimitiveLibrary::Core, primitive.name);
        assert_eq!(block.map(|block| block.outline.is_some()), Some(glyph), "{}", primitive.name);
    }
}

/// The fills of the shapes of a block, in order.
fn fills(sized: &crate::size::Sized) -> Vec<crate::shape::Colour> {
    sized
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect { paint, .. } | Shape::Outline { paint, .. } | Shape::Poly { paint, .. } => paint.fill,
            _ => None,
        })
        .collect()
}

#[test]
fn fill_and_stroke_are_drawn_as_written_and_the_label_takes_the_ink_with_the_more_contrast() {
    use crate::shape::Colour;
    let sized = g_sized("\nterminals {\n    fill \"#64748B\"\n    stroke \"#102030\"\n}\n");
    assert_eq!(fills(&sized), [Colour::Written(0x64_748B, 0x64_748B)]);
    let stroked =
        sized.shapes.iter().any(|shape| matches!(shape, Shape::Rect { paint, .. } if paint.stroke == Some(Colour::Written(0x10_2030, 0x10_2030))));
    assert!(stroked);
    // White has 4.76:1 on `#64748B`, `#1F2328` 3.32:1 (notation 8).
    let label = sized.shapes.iter().find_map(|shape| match shape {
        Shape::Text { runs, .. } => runs.first().map(|run| run.token),
        _ => None,
    });
    assert_eq!(label, Some("ink.light"));
}

#[test]
fn color_gives_the_band_as_written_and_tints_the_body() {
    use crate::shape::Colour;
    let sized = g_banded("\nterminals {\n    color \"#2F6F9F\"\n}\n");
    // The body: `node.fill` mixed with 16 % of the colour, worked out in `colour::tests` for the light theme
    // (`#DEE8F0`); in the dark theme `#20242A` with 16 %: 32 + 15 × 0.16 = 34.4 → 34, 36 + 75 × 0.16 = 48, 42 + 117 × 0.16
    // = 60.72 → 61.
    assert_eq!(fills(&sized).first(), Some(&Colour::Written(0xDE_E8F0, 0x22_303D)));
    assert!(fills(&sized).contains(&Colour::Written(0x2F_6F9F, 0x2F_6F9F)), "{:?}", fills(&sized));
}

/// Notation 7, #269: below the coarse zoom, a compact block is a rectangle in the colours of its body and its outline
/// (`fill`, the tint of `color`, `stroke`); in the standard view, a call keeps `COARSE_NODE`.
#[test]
fn the_coarse_rectangle_of_a_block_takes_its_body_and_its_outline() {
    use crate::shape::{COARSE_NODE, Colour, Paint};
    let written = |rgb| Some(Colour::Written(rgb, rgb));
    let sized = g_sized("\nterminals {\n    fill \"#9F1239\"\n    stroke \"#102030\"\n}\n");
    assert_eq!(sized.coarse, Paint::inks(written(0x9F_1239), written(0x10_2030), COARSE_NODE.width));
    // The tint of `#2F6F9F` worked out by hand in `color_gives_the_band_as_written_and_tints_the_body`, not its band.
    let sized = g_sized("\nterminals {\n    color \"#2F6F9F\"\n}\n");
    assert_eq!(sized.coarse, Paint::inks(Some(Colour::Written(0xDE_E8F0, 0x22_303D)), COARSE_NODE.stroke, COARSE_NODE.width));
    assert_eq!(g_sized("").coarse, COARSE_NODE);
    // The same call in the standard view.
    let callee = format!("labcraft 1\n\n{G}\nterminals {{\n    fill \"#9F1239\"\n}}\n");
    let main = "labcraft 1\n\nfn main(v: f64) -> (r: i64) {\n    r = g(v)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main), ("g.lcf", &callee)]);
    let graph = graph(&checked, &names, "main.lcf");
    let node = graph.nodes.iter().find(|node| matches!(node.kind, Kind::Call { .. })).unwrap();
    assert_eq!(Sizer::new(true).size(node, None, None).coarse, COARSE_NODE);
}

/// The header of a block in standard view: its fill, `None` when it has none of its own, and the inks of its texts; then
/// the outline and the fill of the body.
type Header = (Option<crate::shape::Colour>, Vec<Token>, Option<crate::shape::Colour>, Option<crate::shape::Colour>);

fn painted_header(sized: &crate::size::Sized) -> Header {
    let rects = |of: (i64, i64)| {
        sized.shapes.iter().filter_map(move |shape| match shape {
            Shape::Rect { x: 0, y: 0, width, height, paint, .. } if (*width, *height) == of => Some(*paint),
            _ => None,
        })
    };
    let whole = (sized.width, sized.height);
    let inks = sized.shapes.iter().filter_map(|shape| match shape {
        // Its texts stand in its 24, the first line of terminals at 40.
        Shape::Text { y: 0..2400, runs, .. } => runs.first().map(|run| run.token),
        _ => None,
    });
    (
        rects((sized.width, 2400)).find_map(|paint| paint.fill),
        inks.collect(),
        rects(whole).find_map(|paint| paint.stroke),
        rects(whole).find_map(|paint| paint.fill),
    )
}

/// The nodes of a function in standard view, painted as the reader asks: a call of `lib.g` and a construction of `lib.T`,
/// `lib` with `manifest` and `g` with `sections`, `core.mul`, `errors.merge`, and a call of the project to itself.
fn standard_nodes(manifest: &str, sections: &str, appearance: &crate::Appearance) -> BTreeMap<String, crate::size::Sized> {
    let main = "labcraft 1

use core
use errors
use lib

fn main(v: f64, e: error) -> (r: i64, p: f64, t: lib.T, q: f64, err: error) {
    r = lib.g(v)
    p = core.mul(v, 2.0)
    t = lib.T { x: v }
    q = own(v)
    err = errors.merge(e)
}
";
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    root.files.push(source("main.lcf", main));
    root.files.push(source("own.lcf", "labcraft 1\n\nfn own(x: f64) -> (y: f64) {\n    y = x\n}\n"));
    let mut lib = LibrarySource::new("lib".to_owned(), "lib".to_owned(), Origin::Project);
    lib.files.push(source("g.lcf", &format!("labcraft 1\n\n{G}{sections}")));
    lib.files.push(source("T.lct", "labcraft 1\n\ntype T = struct { x: f64 }\n"));
    lib.manifest = (!manifest.is_empty()).then(|| Ok(manifest.to_owned()));
    root.sub_libraries.push(lib);
    let mut names = Interner::new();
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph_appearing(&checked, &names, "main.lcf", appearance);
    let view = ViewState { standard_everywhere: true, appearance: appearance.clone(), ..ViewState::default() };
    let sized = crate::sizes(&graph, &names, &view, &mut Vec::new(), &mut Vec::new());
    graph.nodes.iter().map(|node| node.key.clone()).zip(sized).collect()
}

/// #1144 (notation 3.1): the header takes the colour that the compact block shows, `color`, then `fill`, then the fill of a
/// band, and the outline takes `stroke`; the body stays in `node.fill`. The colours are those of `libs/visa/labcraft.toml`,
/// `libs/core/mul.lcf` and `libs/errors/merge.lcf`; white has the more contrast on each (notation 8).
#[test]
fn the_header_of_the_standard_view_takes_the_colour_of_the_compact_block() {
    use crate::shape::Colour;
    let written = |rgb| Some(Colour::Written(rgb, rgb));
    let token = |token| Some(Colour::Token(token));
    let light = |count: usize| vec!["ink.light"; count];
    let (fill, stroke) = (token("node.fill"), token("node.stroke"));
    let today = |inks: &[Token]| (None, inks.to_vec(), stroke, fill);
    let code = crate::Appearance::default();

    let visa = "[mask]\ncolor = \"#4E6A8A\"\nstroke = \"#4E6A8A\"\n";
    let nodes = standard_nodes(visa, "", &code);
    assert_eq!(painted_header(&nodes["r"]), (written(0x4E_6A8A), light(2), written(0x4E_6A8A), fill));
    let (mul, _, _, body) = painted_header(&nodes["p"]);
    assert_eq!((mul, body), (written(0x64_748B), fill));
    let (merge, inks, _, body) = painted_header(&nodes["err"]);
    assert_eq!((merge, inks, body), (written(0xAD_3A0B), light(2), fill));
    // A construction has the band of the library of its type, which no colour paints; a function of the project has none.
    assert_eq!(painted_header(&nodes["t"]), (token("band.fill"), vec!["band.text"], stroke, fill));
    assert_eq!(painted_header(&nodes["q"]), today(&["node.title"]));

    // A library with no colour gives the fill of its band, unless the function hides that band.
    assert_eq!(painted_header(&standard_nodes("", "", &code)["r"]), (token("band.fill"), vec!["band.text"; 2], stroke, fill));
    let hidden = "\nterminals {\n    band hidden\n}\n";
    assert_eq!(painted_header(&standard_nodes("", hidden, &code)["r"]), today(&["ink.muted", "node.title"]));
    // `color` goes before `fill`, and only the header shows either.
    let both = "\nterminals {\n    color \"#4E6A8A\"\n    fill \"#FFF7D6\"\n}\n";
    assert_eq!(painted_header(&standard_nodes("", both, &code)["r"]), (written(0x4E_6A8A), light(2), stroke, fill));
    // The dark ink on a light colour, and on `#808080`, where no ink holds 4.5:1, the colour moved as that of a band.
    let filled = |color: &str| painted_header(&standard_nodes("", &format!("\nterminals {{\n    fill \"{color}\"\n}}\n"), &code)["r"]);
    assert_eq!(filled("#FFF7D6"), (written(0xFF_F7D6), vec!["ink.dark"; 2], stroke, fill));
    let moved = crate::colour::band(0x80_8080);
    assert_ne!(moved, 0x80_8080);
    assert_eq!(filled("#808080").0, written(moved));
}

/// #1144: the settings of the compact view hold in the standard view (commands.md 9.7), and no colour changes the size of a
/// node or the place of a terminal.
#[test]
fn the_reader_settles_the_headers_of_the_standard_view_and_no_colour_moves_a_terminal() {
    use crate::shape::Colour;
    let visa = "[mask]\ncolor = \"#4E6A8A\"\nstroke = \"#4E6A8A\"\n";
    let coloured = standard_nodes(visa, "", &crate::Appearance::default());
    let neutral = standard_nodes(visa, "", &crate::Appearance { neutral_blocks: true, ..Default::default() });
    for (key, sized) in &neutral {
        let (fill, _, stroke, _) = painted_header(sized);
        if key == "p" {
            assert_eq!(painted_header(sized), painted_header(&coloured["p"]), "`core` keeps its slate");
        } else {
            assert_eq!((fill, stroke), (None, Some(Colour::Token("node.stroke"))), "{key}");
        }
        let places = |sized: &crate::size::Sized| (sized.width, sized.height, sized.inputs.clone(), sized.outputs.clone());
        assert_eq!(places(sized), places(&coloured[key]), "{key}");
    }
    let colour = labcraft_graph::Rgb::parse("#2F6F9F").unwrap();
    let reader = crate::Appearance { library_colors: [("lib".to_owned(), colour)].into(), ..Default::default() };
    assert_eq!(painted_header(&standard_nodes(visa, "", &reader)["r"]).0, Some(Colour::Written(0x2F_6F9F, 0x2F_6F9F)));
}

// The mask of a library (spec 11.3). `lib.g(x) -> (n)` is called by `main`; the manifest of `lib` is `manifest`, and `sections`
// follows the function. The block is 40 × 40 (11.2), the band 12 high (notation 3.2).

type Masked = (crate::size::Sized, Vec<Vec<(i64, i64)>>, Option<String>);

/// The block of the call to `lib.g`, its outlines and the text of its band, when `lib` has `manifest` and `g` `sections`.
fn masked(manifest: Option<&str>, sections: &str) -> Masked {
    masked_appearing(manifest, sections, &crate::Appearance::default())
}

/// [`masked`], with the blocks painted as the settings of the reader ask.
fn masked_appearing(manifest: Option<&str>, sections: &str, appearance: &crate::Appearance) -> Masked {
    let callee = format!("labcraft 1\n\n{G}{sections}");
    let main = "labcraft 1\n\nuse lib\n\nfn main(v: f64, e: error) -> (r: i64, err: error) {\n    r = lib.g(v)\n    err = e\n}\n";
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    root.files.push(source("main.lcf", main));
    let mut lib = LibrarySource::new("lib".to_owned(), "lib".to_owned(), Origin::Project);
    lib.files.push(source("g.lcf", &callee));
    lib.manifest = manifest.map(|text| Ok(text.to_owned()));
    root.sub_libraries.push(lib);
    let mut names = Interner::new();
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph_appearing(&checked, &names, "main.lcf", appearance);
    let bands = crate::bands(&graph);
    let index = graph.nodes.iter().position(|node| matches!(node.kind, Kind::Call { .. })).unwrap();
    let sizer = Sizer::new(false);
    let sized = sizer.size(&graph.nodes[index], bands[index].as_ref(), None);
    let text = bands[index].as_ref().map(|band| band.text());
    (sized, sizer.take_outlines(), text)
}

#[test]
fn the_band_text_of_a_mask_replaces_the_name_of_the_library_and_is_cut_as_a_name() {
    assert_eq!(masked(None, "").2.as_deref(), Some("lib"));
    assert_eq!(masked(Some("[mask]\nband = \"DMM\"\n"), "").2.as_deref(), Some("DMM"));
    // 11 letters in a block of 40: 40 less 5 on each side, 30, 5 cells at 9: `meas…`, as for the name `measurement` of a
    // library (`bands_that_read_the_same_show_more` gives the cells).
    assert_eq!(masked(Some("[mask]\nband = \"measurement\"\n"), "").2.as_deref(), Some("meas\u{2026}"));
    // A refused band (empty) keeps the name of the library.
    assert_eq!(masked(Some("[mask]\nband = \"\"\n"), "").2.as_deref(), Some("lib"));
}

#[test]
fn the_band_text_of_a_mask_names_the_library_on_the_band_of_its_types() {
    let ty = "labcraft 1\n\ntype StepResult = struct { name: string, ok: bool }\n";
    let main = "labcraft 1\n\nuse lib\n\nfn main(s: string, b: bool) -> (r: lib.StepResult) {\n    r = lib.StepResult { name: s, ok: b }\n}\n";
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    root.files.push(source("main.lcf", main));
    let mut lib = LibrarySource::new("lib".to_owned(), "lib".to_owned(), Origin::Project);
    lib.files.push(source("StepResult.lct", ty));
    lib.manifest = Some(Ok("[mask]\nband = \"DMM\"\n".to_owned()));
    root.sub_libraries.push(lib);
    let mut names = Interner::new();
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let bands: Vec<String> = crate::bands(&graph).into_iter().flatten().map(|band| band.text()).collect();
    assert_eq!(bands, ["DMM"]);
}

#[test]
fn the_colour_of_a_mask_gives_the_band_and_tints_the_body_as_a_color_line_does() {
    use crate::shape::Colour;
    let from_mask = masked(Some("[mask]\ncolor = \"#2F6F9F\"\n"), "").0;
    let from_line = masked(None, "\nterminals {\n    color \"#2F6F9F\"\n}\n").0;
    // The values are those worked out for the `color` line (`color_gives_the_band_as_written_and_tints_the_body`).
    assert_eq!(fills(&from_mask).first(), Some(&Colour::Written(0xDE_E8F0, 0x22_303D)));
    assert!(fills(&from_mask).contains(&Colour::Written(0x2F_6F9F, 0x2F_6F9F)), "{:?}", fills(&from_mask));
    assert_eq!(fills(&from_mask), fills(&from_line));
}

/// The reader's colour of a library (commands.md 9.7) is drawn as a `color` of its mask would be; a function's own
/// `color` stays; `neutral` draws the block as one with no colour at all.
#[test]
fn the_reader_colours_a_library_or_draws_every_block_neutral() {
    let colour = |hex: &str| labcraft_graph::Rgb::parse(hex).unwrap();
    let reader = crate::Appearance { neutral_blocks: false, library_colors: [("lib".to_owned(), colour("#2F6F9F"))].into(), ..Default::default() };
    let mask = Some("[mask]\ncolor = \"#9F2F2F\"\n");
    let coloured = masked_appearing(mask, "", &reader).0;
    assert_eq!(fills(&coloured), fills(&masked(Some("[mask]\ncolor = \"#2F6F9F\"\n"), "").0), "in place of the mask's");
    assert_eq!(fills(&masked_appearing(None, "", &reader).0), fills(&coloured), "a library with no mask too");
    let own = "\nterminals {\n    color \"#123456\"\n}\n";
    assert_eq!(fills(&masked_appearing(mask, own, &reader).0), fills(&masked(None, own).0), "the function's own `color` stays");
    let neutral = crate::Appearance { neutral_blocks: true, ..reader };
    let filled = Some("[mask]\ncolor = \"#9F2F2F\"\nfill = \"#64748B\"\nstroke = \"#102030\"\n");
    assert_eq!(fills(&masked_appearing(filled, own, &neutral).0), fills(&masked(None, "").0));
}

/// `neutral` (commands.md 9.7) draws the blocks of `string` and `errors` with no colour, as those of a library: their
/// files give `fill` and `stroke` (spec A.2), which it takes away.
#[test]
fn neutral_blocks_take_the_colours_of_string_and_errors_away() {
    let source = "labcraft 1

use string

fn main(a: string) -> (t: string) {
    t = string.concat(a)
}
";
    let (checked, names) = checked(&[("main.lcf", source)]);
    let block = |appearance: &crate::Appearance| {
        let graph = graph_appearing(&checked, &names, "main.lcf", appearance);
        match &graph.nodes[0].kind {
            Kind::Call { block: Some(block), .. } => block.colours,
            other => panic!("{other:?}"),
        }
    };
    assert_ne!(block(&crate::Appearance::default()), labcraft_format::block::Colours::default());
    let neutral = crate::Appearance { neutral_blocks: true, ..Default::default() };
    assert_eq!(block(&neutral), labcraft_format::block::Colours::default());
}

#[test]
fn the_fill_and_the_stroke_of_a_mask_are_drawn_as_written() {
    use crate::shape::Colour;
    let sized = masked(Some("[mask]\nfill = \"#64748B\"\nstroke = \"#102030\"\n"), "").0;
    assert_eq!(fills(&sized).first(), Some(&Colour::Written(0x64_748B, 0x64_748B)));
    let stroked =
        sized.shapes.iter().any(|shape| matches!(shape, Shape::Rect { paint, .. } if paint.stroke == Some(Colour::Written(0x10_2030, 0x10_2030))));
    assert!(stroked);
}

#[test]
fn the_band_place_of_a_mask_is_followed_and_a_band_line_of_the_function_wins() {
    // Above a block of 40: 12 high from -12 (notation 3.2); inside: at the top, 12 high from 0.
    // (Its height is 12 and the 2 of its rounded corner that it overlaps with the block: only its top is checked.)
    assert_eq!(band_rect(&masked(Some("[mask]\nband_place = \"above\"\n"), "").0).map(|rect| rect.0), Some(-1200));
    assert_eq!(band_rect(&masked(Some("[mask]\nband_place = \"hidden\"\n"), "").0), None);
    assert_eq!(band_rect(&masked(Some("[mask]\nband_place = \"above\"\n"), "\nterminals {\n    band inside\n}\n").0), Some((0, 1200)));
    assert_eq!(band_rect(&masked(Some("[mask]\nband_place = \"inside\"\n"), "\nterminals {\n    band hidden\n}\n").0), None);
}

#[test]
fn the_outline_of_a_mask_is_drawn_and_a_function_with_its_own_keeps_it() {
    let items =
        "path (0, 0) (w, 0) (w, h) (0, h)\nleft terminal { path (0, -4) (-4, 0) (0, 4) }\nright terminal { path (0, -2) (4, -2) (4, 2) (0, 2) }";
    let manifest = format!("[mask]\noutline = '''\n{items}\n'''\n");
    let (sized, outlines, _) = masked(Some(&manifest), "");
    assert_eq!((sized.width, sized.height), (4000, 4000));
    assert_eq!((sized.inputs.clone(), sized.outputs.clone()), (vec![(400, 800)], vec![(4400, 800)]));
    // The polygon worked out by hand in `a_block_with_an_outline_draws_it_and_its_terminals_start_on_it`.
    let expected =
        vec![(0, 0), (4000, 0), (4000, 600), (4400, 600), (4400, 1000), (4000, 1000), (4000, 4000), (0, 4000), (0, 1200), (400, 800), (0, 400)];
    assert!(outline_polygons(&(sized, outlines)).contains(&expected));
    // The own `outline` section wins: `template block` is the ordinary block.
    let own = masked(Some(&manifest), "\noutline {\n    template block\n}\n");
    assert!(outline_polygons(&(own.0.clone(), own.1)).is_empty());
    assert_eq!((own.0.inputs, own.0.outputs), (vec![(0, 800)], vec![(4000, 800)]));
    // The D of the primitives, by the template of the mask.
    let d = masked(Some("[mask]\noutline = \"template d\"\n"), "");
    let polygons = outline_polygons(&(d.0, d.1));
    // With a band, the outline is drawn twice, the fill under the band and the stroke over it (`shaped`): the same points.
    assert_eq!(polygons.len(), 2, "{polygons:?}");
    assert_eq!(polygons[0], polygons[1]);
    for point in d_tangents(4000, 4000, false) {
        assert!(polygons[0].contains(&point), "{point:?}");
    }
}

#[test]
fn each_field_of_the_function_wins_alone_and_the_others_come_from_the_mask() {
    use crate::shape::Colour;
    // Mask `color`, function `fill`: the body is the fill of the function, the band the colour of the mask.
    let sized = masked(Some("[mask]\ncolor = \"#2F6F9F\"\n"), "\nterminals {\n    fill \"#64748B\"\n}\n").0;
    assert_eq!(fills(&sized).first(), Some(&Colour::Written(0x64_748B, 0x64_748B)));
    assert!(fills(&sized).contains(&Colour::Written(0x2F_6F9F, 0x2F_6F9F)), "{:?}", fills(&sized));
    // Mask `fill`, function `color`: the reverse.
    let sized = masked(Some("[mask]\nfill = \"#64748B\"\n"), "\nterminals {\n    color \"#2F6F9F\"\n}\n").0;
    assert_eq!(fills(&sized).first(), Some(&Colour::Written(0x64_748B, 0x64_748B)));
    assert!(fills(&sized).contains(&Colour::Written(0x2F_6F9F, 0x2F_6F9F)), "{:?}", fills(&sized));
    // The same field: the function wins.
    let sized = masked(Some("[mask]\nfill = \"#000000\"\n"), "\nterminals {\n    fill \"#64748B\"\n}\n").0;
    assert_eq!(fills(&sized).first(), Some(&Colour::Written(0x64_748B, 0x64_748B)));
}

#[test]
fn a_mask_with_only_the_default_band_place_draws_the_same_shapes_as_no_mask() {
    // Spec 11.4: a block with no `terminals` section has the places of an empty one; `inside` is the default (11.3).
    let plain = masked(None, "");
    let same = masked(Some("[mask]\nband_place = \"inside\"\n"), "");
    // `lanes` (the wires off their side) holds `None` for each terminal when a section exists, empty without one: not a shape.
    assert_eq!(plain.0.shapes, same.0.shapes);
    assert_eq!((plain.0.width, plain.0.height, &plain.0.inputs, &plain.0.outputs), (same.0.width, same.0.height, &same.0.inputs, &same.0.outputs));
    assert_eq!(plain.1, same.1);
}

// The block of the function drawn, alone, for the view `Block` (ide.md 3). Values worked out from spec 11.2: a block of
// `top 5` is (5 + 1) × 8 = 48 wide; without `left`, a small block keeps the 4 places of notation 3.2, 40 high.

/// The block of the function of `shown` among `files`.
fn own_of(files: &[(&str, &str)], manifest: Option<&str>, shown: &str) -> crate::OwnBlock {
    own_appearing(files, manifest, shown, &crate::Appearance::default())
}

/// [`own_of`], in the reader's `appearance`.
fn own_appearing(files: &[(&str, &str)], manifest: Option<&str>, shown: &str, appearance: &crate::Appearance) -> crate::OwnBlock {
    let mut names = Interner::new();
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    let mut lib = LibrarySource::new("lib".to_owned(), "lib".to_owned(), Origin::Project);
    for (path, text) in files {
        match path.strip_prefix("lib/") {
            Some(file) => lib.files.push(source(file, text)),
            None => root.files.push(source(path, text)),
        }
    }
    lib.manifest = manifest.map(|text| Ok(text.to_owned()));
    root.sub_libraries.push(lib);
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    let index = index_of(&checked, shown);
    // An export never has it: only a session asks for it.
    let Drawn::Drawing(drawing) = draw(&checked, index, &names, &ViewState::default(), &DiagramLimits::default()) else { panic!("not drawn") };
    assert!(drawing.block.is_none());
    crate::own_block(&checked, index, &names, appearance, &DiagramLimits::default()).expect("the block of the function")
}

#[test]
fn the_block_of_a_function_is_drawn_alone_with_what_its_section_writes() {
    let g = "labcraft 1\n\nfn g(x: f64, y: f64) -> (n: i64) {\n    n = 1\n}\n\nterminals {\n    top 5\n    top 3 y\n    color \"#2f6f9f\"\n}\n";
    let own = own_of(&[("g.lcf", g)], None, "g.lcf");
    // One node, its box 48 × 40, inside the drawing, with a margin around what it draws.
    assert_eq!(own.drawing.placed.len(), 1);
    let placed = &own.drawing.placed[0];
    assert_eq!((placed.width, placed.height), (4800, 4000));
    assert_eq!(placed.callee, "g.lcf");
    assert!(own.drawing.loose.is_empty(), "no frame");
    for shape in own.drawing.groups.iter().flat_map(|group| group.shapes.iter()) {
        let (left, top, right, bottom) = crate::extent(shape);
        assert!(left >= 0 && top >= 0 && right <= own.drawing.width && bottom <= own.drawing.height, "{shape:?}");
    }
    let captions: Vec<&str> = own.drawing.ports.iter().filter(|port| !port.order).map(|port| port.caption.as_str()).collect();
    assert_eq!(captions, ["x", "y", "n"]);
    // The sizes in force; `top` written, `left` not. The line `top 3 y` needs 3 places on the top side; on the left and
    // the right, `x` and `n` need a place each, and a side grows by two places from 0 to hold them: 2.
    assert_eq!((own.top, own.left), (5, 4));
    assert_eq!((own.written.top, own.written.left), (Some(5), None));
    assert_eq!(own.least, (3, 2));
    assert_eq!(own.written.color.as_deref(), Some("#2F6F9F"));
    assert_eq!((own.written.fill.as_deref(), own.written.band.as_deref(), own.written.outline.as_ref()), (None, None, None));
    // The root library has no band, and the commands can change it.
    assert_eq!(own.library, "");
    assert_eq!(own.manifest, "labcraft.toml");
    assert_eq!(own.fixed, "");
    assert_eq!(own.mask, crate::BlockFields::default());
}

#[test]
fn the_block_of_a_function_says_what_the_mask_of_its_library_gives() {
    let g = format!("labcraft 1\n\n{G}\nterminals {{\n    band hidden\n}}\n\noutline {{\n    template block\n}}\n");
    let manifest = "[mask]\nband_place = \"above\"\ncolor = \"#B45309\"\nstroke = \"#78350f\"\noutline = '''\ntemplate d\n'''\n";
    let own = own_of(&[("lib/g.lcf", &g)], Some(manifest), "g.lcf");
    assert_eq!(own.library, "lib");
    assert_eq!(own.mask.band.as_deref(), Some("above"));
    assert_eq!((own.mask.color.as_deref(), own.mask.fill.as_deref(), own.mask.stroke.as_deref()), (Some("#B45309"), None, Some("#78350F")));
    assert_eq!(own.mask.outline, Some(crate::OutlineChoice::Template("d".to_owned())));
    assert_eq!((own.mask.top, own.mask.left), (None, None));
    // Its own lines: the band, and the ordinary block in place of the D of the mask.
    assert_eq!(own.written.band.as_deref(), Some("hidden"));
    assert_eq!(own.written.outline, Some(crate::OutlineChoice::Template("block".to_owned())));
    assert_eq!(own.written.color, None);
}

#[test]
fn the_block_of_an_extern_or_of_a_drawn_outline_says_so() {
    let f = "labcraft 1\n\nextern rust(crate: \"some\", function: \"f\")\nfn f(a: f64) -> (b: f64)\n\noutline {\n    path (0, 0) (w, 0) (w, h) (0, h)\n}\n";
    let own = own_of(&[("f.lcf", f)], None, "f.lcf");
    assert!(own.fixed.contains("`extern`"), "{}", own.fixed);
    assert_eq!(own.written.outline, Some(crate::OutlineChoice::Path));
}

#[test]
fn the_least_left_side_holds_the_terminals_that_no_line_places() {
    // No section: six inputs on the left, grown by two places from 0 (spec 11.2): 6. No line asks for the top side: 1.
    let f = "labcraft 1

fn f(a: f64, b: f64, c: f64, d: f64, e: f64, g: f64) -> (n: i64) {
    n = 1
}
";
    let own = own_of(&[("f.lcf", f)], None, "f.lcf");
    assert_eq!(own.least, (1, 6));
    assert_eq!((own.written.top, own.written.left), (None, None));
}

/// Color by type (notation 4.3): in the mode the number wires of `ARMS` (`f64`, `i64`), their terminals and their names
/// take `type.number`, which the SVG then defines; without it, as with `--one-ink`, no `type.*` is drawn or defined (8). A
/// name in either paint is still the one that a bubble of a run moves (6.1).
#[test]
fn color_by_type_paints_the_number_wires_and_only_its_svg_defines_the_tokens() {
    let mode = ViewState { appearance: crate::Appearance { by_type: true, ..Default::default() }, ..ViewState::default() };
    let (plain, coloured) = (drawn_with(&ViewState::default()), drawn_with(&mode));
    assert!(!plain.by_type && coloured.by_type);
    let names = |drawing: &crate::Drawing| -> Vec<&'static str> {
        let texts = drawing.groups.iter().filter(|group| group.wire.is_some()).flat_map(|group| &group.shapes);
        texts
            .filter(|shape| crate::values::is_wire_name(shape))
            .filter_map(|shape| match shape {
                Shape::Text { runs, .. } => runs.first().map(|run| run.token),
                _ => None,
            })
            .collect()
    };
    let (plain_names, coloured_names) = (names(&plain), names(&coloured));
    assert!(!coloured_names.is_empty() && coloured_names.len() == plain_names.len(), "{plain_names:?} {coloured_names:?}");
    assert!(plain_names.iter().all(|token| *token == "ink.muted") && coloured_names.iter().all(|token| *token == "type.number"));
    let (plain_svg, coloured_svg) = (svg(&plain, crate::Theme::Light), svg(&coloured, crate::Theme::Light));
    assert!(!plain_svg.contains("type-"), "{plain_svg}");
    assert!(coloured_svg.contains("--type-number: #034E41;") && coloured_svg.contains("var(--type-number)"), "{coloured_svg}");
}

/// Notation 4.3, by its list: in the mode each data family has its token, an array that of its element; error,
/// resource and order keep theirs, and the name of a wire of theirs stays muted. Out of the mode, `wire.data`.
#[test]
fn each_family_has_its_token_in_the_mode_and_the_others_keep_theirs() {
    let family = |base: Base, dimensions: u8| Family { base, dimensions };
    let coloured = [
        (Base::Number, "type.number"),
        (Base::Bool, "type.boolean"),
        (Base::Text, "type.text"),
        (Base::Enum, "type.enum"),
        (Base::Struct, "type.struct"),
        (Base::Function, "type.function"),
    ];
    for (base, token) in coloured {
        for dimensions in [0, 1, 2] {
            let of = family(base, dimensions);
            assert_eq!(crate::size::by_type(true, || (crate::size::wire_token(of), crate::size::name_token(of))), (token, token));
            assert_eq!((crate::size::wire_token(of), crate::size::name_token(of)), ("wire.data", "ink.muted"));
        }
    }
    for (base, token) in [
        (Base::Error, "wire.error"),
        (Base::Session, "wire.resource"),
        (Base::Order, "wire.order"),
        (Base::Queue, "wire.channel"),
        (Base::Notifier, "wire.channel"),
    ] {
        let of = family(base, 0);
        assert_eq!(
            crate::size::by_type(true, || (crate::size::wire_style(of, "node.fill").token, crate::size::name_token(of))),
            (token, "ink.muted")
        );
    }
}

/// Notation 4.3: a value that an `after:` reads before a node reads it as data keeps the colour of its family on its
/// name; the order wire keeps `wire.order`.
#[test]
fn the_name_of_a_value_read_first_as_an_order_takes_its_family() {
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64, w: f64) -> (y: f64, z: f64) {\n    a = core.add(x, 1.0)\n    y = core.mul(w, 2.0, after: a)\n    z = core.neg(a)\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
    let mode = ViewState { appearance: crate::Appearance { by_type: true, ..Default::default() }, ..ViewState::default() };
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &mode, &DiagramLimits::default()) else { panic!() };
    let group = drawing.groups.iter().find(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "a")).unwrap();
    let painted: Vec<&str> = group
        .shapes
        .iter()
        .filter(|shape| crate::values::is_wire_name(shape))
        .filter_map(|shape| match shape {
            Shape::Text { runs, .. } => runs.first().map(|run| run.token),
            _ => None,
        })
        .collect();
    assert!(!painted.is_empty() && painted.iter().all(|token| *token == "type.number"), "{painted:?}");
}

/// #284, notation 4.1: a value read as an order (`after:`) and as a value is led by the value whichever reader comes
/// first: its junctions in the paint of the value, its trunk drawn as the value from its source, the order wire dotted
/// only from where it leaves it, a source for its bubble, and its first reader, along which the bubble moves (6.1), a
/// reader of the value. The lines go in the canonical order (spec 5.2), by the name they bind: with the order on `y`,
/// the order reads first; with it on `z`, the value does.
#[test]
fn a_value_read_first_as_an_order_leads_its_net_as_a_value() {
    for (ordered, data) in [("y", "z"), ("z", "y")] {
        let main = format!(
            "labcraft 1\n\nuse core\n\nfn main(x: f64, w: f64) -> (y: f64, z: f64) {{\n    a = core.add(x, 1.0)\n    {ordered} = core.mul(w, 2.0, after: a)\n    {data} = core.neg(a)\n}}\n"
        );
        let (checked, names) = checked(&[("main.lcf", &main)]);
        assert!(checked.report.diagnostics().is_empty(), "{:?}", checked.report.diagnostics());
        let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
            panic!()
        };
        let group = drawing.groups.iter().find(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "a")).unwrap();
        let wire = group.wire.as_ref().unwrap();
        assert!(wire.source.is_some(), "{ordered:?}");
        let junctions: Vec<_> = group
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Circle { paint, .. } => Some(paint.fill_token()),
                _ => None,
            })
            .collect();
        assert!(!junctions.is_empty() && junctions.iter().all(|token| *token == Some("wire.data")), "{ordered:?}: {junctions:?}");
        // Where the net starts: the output of `a`, the first point of each branch.
        let start = wire.readers.first().and_then(|(_, branch)| branch.first().copied()).unwrap();
        let wires: Vec<_> = group
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Wire { points, style } => Some((points.first().copied(), style.token)),
                _ => None,
            })
            .collect();
        let from_start: Vec<_> = wires.iter().filter(|(first, _)| *first == Some(start)).map(|(_, token)| *token).collect();
        assert_eq!(from_start, ["wire.data"], "{ordered:?}: {wires:?}");
        // The first wire drawn, which the preview of a drag takes for the whole net, is the value.
        assert_eq!(wires.first().map(|(_, token)| *token), Some("wire.data"), "{ordered:?}: {wires:?}");
        assert_eq!(wires.iter().filter(|(_, token)| *token == "wire.order").count(), 1, "{ordered:?}: {wires:?}");
        let readers: Vec<_> = wire.readers.iter().map(|(form, _)| form.clone().unwrap_or_default()).collect();
        assert_eq!(readers, [format!("{data}.x"), format!("{ordered}.after")], "{ordered:?}");
    }
}

/// The view `Block` draws the block as the canvas draws its calls, in the reader's appearance: in the mode of color by type
/// its number terminals take `type.number` (notation 4.3), and without it none does.
#[test]
fn the_view_block_follows_color_by_type() {
    let g = "labcraft 1

fn g(x: f64, y: bool) -> (n: i64) {
    n = 1
}
";
    let mode = crate::Appearance { by_type: true, ..Default::default() };
    let coloured = svg(&own_appearing(&[("g.lcf", g)], None, "g.lcf", &mode).drawing, crate::Theme::Light);
    let plain = svg(&own_of(&[("g.lcf", g)], None, "g.lcf").drawing, crate::Theme::Light);
    assert!(coloured.contains("var(--type-number)") && coloured.contains("var(--type-boolean)"), "{coloured}");
    assert!(!plain.contains("type-"), "{plain}");
}

/// #274: nodes that the file places close together, as in the issue: `open` ends at 139, the first `query_f64` starts
/// at 163 and ends at 203, the second starts at 243. A wire between two terminals at one height with nothing between
/// them is straight, and a wire that must bend does so in the gap: never past the terminal it reaches and back. With
/// the first `query_f64` at 128, its block starting at 147, the gap of 8 is narrower than a vertical and its margins,
/// and the vertical comes closer to the blocks, still between them. At 120, its block starts at 139, where that of `open`
/// ends: the vertical runs along the two edges, inside neither block.
#[test]
fn wires_between_nodes_placed_close_together_take_the_gaps() {
    let main = |first: i64| {
        format!(
            "labcraft 1

use dev

fn main(resource: string, err: error = none) -> (err: error) {{
                 s, e1 = dev.open(resource, err: err)
    _, s2, e2 = dev.query_f64(s, \"A\", err: e1)
                 _, _, e3 = dev.query_f64(s2, \"B\", err: e2)
    err = e3
}}

layout {{
    frame size (400, 120)
                 node s at (80, 24)
    node s2 at ({first}, 24)
    node e3 at (224, 24)
}}
"
        )
    };
    for first in [144, 128, 120] {
        let text = main(first);
        let mut files = BENCH;
        files[0] = ("main.lcf", &text);
        let drawing = drawing_with(&files);
        for value in ["s2", "e2", "e1"] {
            let found = branches(wire_of(&drawing, value));
            assert!(found.iter().all(|branch| branch.len() == 2 && branch[0].1 == branch[1].1), "{first}: {value}: {found:?}");
        }
        let found = branches(wire_of(&drawing, "s"));
        let [branch] = found.as_slice() else { panic!("{found:?}") };
        let (from, to) = (branch[0].0, branch[branch.len() - 1].0);
        assert!(branch.iter().all(|&(x, _)| from <= x && x <= to), "{first}: {branch:?}");
        if first == 120 {
            assert!(branch.iter().all(|&(x, _)| x == from), "{first}: {branch:?}");
        } else {
            assert!(branch.len() == 4 && from < branch[1].0 && branch[1].0 < to, "{first}: {branch:?}");
        }
    }
}

/// #192, point 3: a node that the file places right after the name of the terminal on the left of the frame, `xx`, from 16
/// to 28.04, at 36 in the frame, 92 in the drawing (whose frame starts at 56): its wire bends before the block, not inside it.
#[test]
fn a_wire_bends_before_a_node_placed_over_the_names_of_the_frame() {
    let main = "labcraft 1

use core

fn main(xx: f64) -> (y: f64) {
    a = core.add(xx, xx)
    b = core.add(a, xx)
                    c = core.add(b, a)
    y = c
}

layout {
    node a at (36, 60)
}
";
    let drawing = drawing_of(main);
    let found = branches(wire_of(&drawing, "xx"));
    let into: Vec<_> = found.iter().filter(|branch| branch.last().is_some_and(|&(x, _)| x == 9200)).collect();
    assert!(!into.is_empty(), "{found:?}");
    assert!(into.iter().all(|branch| branch.iter().all(|&(x, _)| x <= 9200)), "{found:?}");
}

/// #781: a constant that the file places along the top, 120 wide, over `a` (80 to 96) and `b` (160 to 176) which a wire
/// links, does not send that wire round them (notation 2.2). At 56 and 72 it covers the gap from `a` to `b`, at 136 the
/// gap from `b` to `y` (240 to 256), at 200 none: at each, the wire `a`, under it, is the one it gives at 240, where it
/// overlaps only `y`, and each of `a` and `b` goes right from its source to its reader, never above the row. At 56 its
/// names on the right reach past those of `b`, so the channel after `b` starts further right, and the wire `b` with it.
/// At 72, as in the issue, where neither its left nor its right, nor its names, reach past what `a` and `b` reach, so are
/// `x` and `b`: no wire changes but those of the frame on the right, which is narrower.
#[test]
fn a_node_over_two_linked_ones_changes_none_of_their_wires() {
    let main = |x: i64| {
        format!(
            "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {{\n    a = core.add(x, 1.0)\n    b = core.mul(a, 2.0)\n    \
             k = \"SYST:REM\"\n    y = core.abs(b)\n    z = 2.0\n}}\n\nlayout {{\n    node a at (80, 72)\n    node b at (160, 72)\n    \
             node k at ({x}, 8) size (120, 16)\n    node y at (240, 72)\n}}\n"
        )
    };
    let wires = |drawing: &crate::Drawing| -> Vec<Vec<(i64, i64)>> {
        ["x", "a", "b"].iter().flat_map(|value| branches(wire_of(drawing, value)).into_iter().cloned()).collect()
    };
    let aside = drawing_of(&main(240));
    assert_eq!(wires(&drawing_of(&main(72))), wires(&aside), "k at 72");
    for x in [56, 72, 136, 200] {
        let drawing = drawing_of(&main(x));
        assert_eq!(branches(wire_of(&drawing, "a")), branches(wire_of(&aside, "a")), "k at {x}");
        let block = |key: &str| drawing.placed.iter().find(|placed| placed.key.ends_with(key)).map(|placed| placed.y).unwrap();
        for value in ["a", "b"] {
            let found = branches(wire_of(&drawing, value));
            let [branch] = found.as_slice() else { panic!("{found:?}") };
            assert!(branch.windows(2).all(|pair| pair[0].0 <= pair[1].0), "k at {x}: {value}: {branch:?}");
            assert!(branch.iter().all(|&(_, y)| y >= block("a").min(block("b"))), "k at {x}: {value}: {branch:?}");
        }
    }
}

/// #781: a node that the file places over the names of the terminals of the frame, above them: the two wires that rise to
/// it come back over those names, as far as the terminals, 8 from the edge of the frame, left of its block, 8 apart when the
/// 24 they need fit before it (notation 2.2), so from 32. Before, they all ran on its left edge, one over the other. Nearer
/// than 32, or with a constant that reaches past the edge, the frame grows to the left to hold it (notation 2.1, #887): they are 8
/// apart too.
#[test]
fn the_wires_into_a_node_over_the_names_of_the_frame_keep_apart() {
    let (sum, choice) = ("core.add(p, q)", "core.select(true, p, q)");
    for (call, at) in
        [(sum, "(24, 8)"), (sum, "(28, 0)"), (sum, "(32, 8)"), (sum, "(36, 16)"), (sum, "(20, 8)"), (choice, "(24, 8)"), (choice, "(36, 16)")]
    {
        let main = format!(
            "labcraft 1\n\nuse core\n\nfn main(p: f64, q: f64, r: f64) -> (y: f64) {{\n    a = {call}\n    \
             b = core.add(a, r)\n    y = b\n}}\n\nlayout {{\n    node a at {at}\n}}\n"
        );
        let drawing = drawing_of(&main);
        let block = drawing.placed.iter().find(|placed| placed.key.ends_with('a')).unwrap();
        // The vertical segments of `p` and `q`: their x, and their heights.
        let mut verticals: Vec<(i64, (i64, i64))> = Vec::new();
        for value in ["p", "q"] {
            for branch in branches(wire_of(&drawing, value)) {
                for pair in branch.windows(2).filter(|pair| pair[0].0 == pair[1].0 && pair[0].1 != pair[1].1) {
                    verticals.push((pair[0].0, (pair[0].1.min(pair[1].1), pair[0].1.max(pair[1].1))));
                }
            }
        }
        assert_eq!(verticals.len(), 2, "{at}: {verticals:?}");
        assert!(verticals.iter().all(|&(x, _)| x < block.x), "{at}: {verticals:?} against {}", block.x);
        assert_eq!((verticals[0].0 - verticals[1].0).abs(), 800, "{at}: {verticals:?}");
    }
}

/// A neutral node taller than what stood above the error axis grows the placement upward: every node moves down by the
/// same, and `shift_between` finds that shift, which the canvas follows and the figure of stability leaves out (#266).
#[test]
fn a_placement_that_grows_upward_shifts_the_whole_drawing() {
    let drawn = |main: &str| {
        let mut files = BENCH;
        files[0].1 = main;
        let (checked, names) = checked(&files);
        let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
            panic!("not drawn")
        };
        drawing
    };
    let before = drawn(&MAIN.replace("core.add(raw, 1.5)", "core.abs(raw)"));
    let after = drawn(&MAIN.replace("    value = core.add(raw, 1.5)", "    probe = core.select(true, raw, raw)\n    value = core.abs(probe)"));
    let shifts: Vec<(String, i64, i64)> = before
        .placed
        .iter()
        .filter_map(|was| after.placed.iter().find(|now| now.key == was.key).map(|now| (was.key.clone(), now.x - was.x, now.y - was.y)))
        .filter(|(key, _, _)| !key.ends_with("value"))
        .collect();
    let dy = shifts.first().map(|shift| shift.2).unwrap();
    assert!(dy > 0, "the placement grows upward: {shifts:?}");
    assert!(shifts.iter().all(|shift| shift.2 == dy), "{shifts:?}");
    assert_eq!(crate::shift_between(&before, &after), (0, dy));
    assert_eq!(crate::shift_between(&before, &before), (0, 0));
    let mut one_lower = before.clone();
    one_lower.placed[0].y += 4000;
    assert_eq!(crate::shift_between(&before, &one_lower), (0, 0), "one node of many is not the whole drawing");
}

/// A node that the file moves moved, even when it is the only one, or most of them: an undo, an agent, a `layout` entry
/// written by hand does not scroll the canvas (#266).
#[test]
fn a_node_that_the_file_moves_is_not_a_shift_of_the_whole_drawing() {
    let shift = |before: &str, after: &str| {
        let main = |layout: &str| {
            format!(
                "labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64) -> (c: f64, d: f64, e: f64) {{\n    c = core.add(a, b)\n    \
                 d = core.mul(a, b)\n    e = core.sub(a, b)\n}}\n\nlayout {{\n{layout}}}\n"
            )
        };
        let drawn = |layout: &str| {
            let (checked, names) = checked(&[("main.lcf", &main(layout))]);
            let file = index_of(&checked, "main.lcf");
            assert_eq!(checked.counts_of(file).errors, 0);
            let Drawn::Drawing(drawing) = draw(&checked, file, &names, &ViewState::default(), &DiagramLimits::default()) else { panic!("not drawn") };
            drawing
        };
        crate::shift_between(&drawn(before), &drawn(after))
    };
    assert_eq!(shift("    node c at (200, 100)\n", "    node c at (200, 140)\n"), (0, 0), "the only node placed");
    let all = |y: i64| format!("    node c at (200, {y})\n    node d at (200, {})\n    node e at (200, {})\n", y + 80, y + 160);
    assert_eq!(shift(&all(100), &all(140)), (0, 0), "every node moved by the file");
}

/// A `handle` off the error chain, over `step` which is on it, with two nodes in its arm.
const OFF_THE_CHAIN: &str = "labcraft 1

use core

fn main(a: f64, b: f64, err: error = none) -> (y: f64, err: error) {
    e1 = step(err: err)
    y = handle e1 {
        ok => {
            s = core.add(a, b)
            t = core.mul(s, b)
            yield t
        }
        _ => yield a
    }
    e2 = step(err: e1)
    e3 = step(err: e2)
    e4 = step(err: e3)
    err = step(err: e4)
}
";

fn off_the_chain(layout: &str) -> crate::Drawing {
    drawing_with_steps(&if layout.is_empty() { OFF_THE_CHAIN.to_owned() } else { format!("{OFF_THE_CHAIN}\nlayout {{\n{layout}}}\n") })
}

/// `main` drawn beside `step`, a node of the error chain.
fn drawing_with_steps(main: &str) -> crate::Drawing {
    let (checked, names) = checked(&[("main.lcf", main), ("step.lcf", "labcraft 1\n\nfn step(err: error = none) -> (err: error) {}\n")]);
    let file = index_of(&checked, "main.lcf");
    assert_eq!(checked.counts_of(file).errors, 0, "{:?}", checked.report.diagnostics());
    let Drawn::Drawing(drawing) = draw(&checked, file, &names, &ViewState::default(), &DiagramLimits::default()) else { panic!("not drawn") };
    drawing
}

/// The entry of `layout` that places the node `name` of `drawing` `by` units from where it stands in its frame.
fn entry_from(drawing: &crate::Drawing, name: &str, by: (i64, i64)) -> String {
    let at = drawing.placed.iter().position(|placed| placed.name == name).unwrap();
    let (x, y) = drawing.in_frame(at).unwrap();
    format!("    node {name} at ({}, {})\n", x / 100 + by.0, y / 100 + by.1)
}

/// A node moved down in an arm makes its structure taller. Off the error chain, the structure stands over the block below
/// it (notation 2.1), so the two part by as much as it grows: the canvas follows the frame of the arm, so the node is on
/// the screen where it was dropped, and the chain goes down (#724). Its undo, the same move the other way, does too.
#[test]
fn a_frame_that_grows_downward_off_the_chain_stays_where_it_was_on_the_screen() {
    let before = off_the_chain("");
    // From the bottom of the structure to the block of the chain under it.
    let gap = |drawing: &crate::Drawing| {
        let (over, below) = (placed_named(drawing, "y"), placed_named(drawing, "e2"));
        below.y - over.y - over.height
    };
    for by in [8, 16, 64, -40] {
        let after = off_the_chain(&entry_from(&before, "t", (0, by)));
        assert_eq!(gap(&after), gap(&before), "by {by}: the structure stands where it stood over the chain");
        let shift = crate::shift_between(&before, &after);
        let on_screen = |name: &str| {
            let (was, now) = (placed_named(&before, name), placed_named(&after, name));
            (now.x - shift.0 - was.x, now.y - shift.1 - was.y)
        };
        assert_eq!(on_screen("t"), (0, by * 100), "by {by}: where it was dropped");
        // The bottom of `t` was less than 64 over the bottom of its frame, so the frame is taller, and the chain lower.
        if by == 64 {
            let grew = placed_named(&after, "y").height - placed_named(&before, "y").height;
            assert!(grew > 0, "the structure did not grow");
            assert_eq!(on_screen("e2"), (0, grew), "the chain goes down by what the structure grew");
        }
        let undone = crate::shift_between(&after, &before);
        assert_eq!(undone, (-shift.0, -shift.1), "by {by}: its undo");
    }
}

/// A `handle` off the error chain whose arm holds `lines`, over `step` four times on the chain.
fn arm_of(lines: &[&str], layout: &str) -> crate::Drawing {
    let lines: String = lines.iter().map(|line| format!("            {line}\n")).collect();
    let layout = if layout.is_empty() { String::new() } else { format!("\nlayout {{\n{layout}}}\n") };
    drawing_with_steps(&format!(
        "labcraft 1\n\nuse core\n\nfn main(a: f64, c: bool, err: error = none) -> (y: f64, err: error) {{\n    e1 = step(err: err)\n    \
         y = handle e1 {{\n        ok => {{\n{lines}            yield a\n        }}\n        _ => yield a\n    }}\n    \
         e2 = step(err: e1)\n    e3 = step(err: e2)\n    e4 = step(err: e3)\n    err = step(err: e4)\n}}\n{layout}"
    ))
}

/// The first move of a node without a name gives it a label, so another key, and can move its line (commands.md 6.7): the
/// canvas follows its frame all the same, and at its undo, whatever else the arm holds.
#[test]
fn a_node_that_gets_its_label_with_its_move_stays_where_it_was_dropped() {
    let (neg, abs, low) = ("_ = core.neg(a)", "_ = core.abs(a)", "#low: _ = core.neg(a)");
    let add = "k = core.add(a, a)";
    let nested = ["k = match c {", "    true => yield a", "    _ => yield 0.0", "}"];
    let cases: [(Vec<&str>, Vec<&str>); 5] = [
        (vec![neg], vec![low]),
        (vec![neg, abs], vec![low, abs]),
        (vec![neg, abs], vec![abs, low]),
        (vec![neg, add], vec![add, low]),
        ([&[neg], &nested[..]].concat(), [&nested[..], &[low]].concat()),
    ];
    for (was, now) in cases {
        let before = arm_of(&was, "");
        // `core.neg` by its line: the arm starts at line 9.
        let line = 9 + was.iter().position(|line| line.contains("core.neg")).unwrap() as u32;
        let at = before.placed.iter().position(|placed| placed.line == line).unwrap();
        let (x, y) = before.in_frame(at).unwrap();
        for by in [64, 400, -40] {
            let after = arm_of(&now, &format!("    node #low at ({}, {})\n", x / 100, y / 100 + by));
            let low = placed_named(&after, "#low");
            assert_ne!(before.placed[at].key, low.key, "its label is its key");
            let shift = crate::shift_between(&before, &after);
            let dropped = (before.placed[at].x, before.placed[at].y + by * 100);
            assert_eq!((low.x - shift.0, low.y - shift.1), dropped, "{now:?} by {by}: where it was dropped");
            assert_eq!(crate::shift_between(&after, &before), (-shift.0, -shift.1), "{now:?} by {by}: its undo");
        }
    }
}

/// A node added free in an arm is not a move: the placement puts it, and the canvas follows what the most nodes share, and
/// the same way back, even when the line of the new node is that of a node that the file fixes.
#[test]
fn a_node_added_free_in_an_arm_is_not_a_move_of_its_frame() {
    let (s, t) = ("s = core.neg(a)", "t = core.abs(a)");
    let free = arm_of(&[s, t], "");
    let layout = format!("{}{}", entry_from(&free, "s", (0, 0)), entry_from(&free, "t", (0, 40)));
    let before = arm_of(&[s, t], &layout);
    let after = arm_of(&["k = core.add(a, a)", "l = core.mul(a, a)", s, t], &layout);
    let chain = placed_named(&after, "e3").y - placed_named(&before, "e3").y;
    assert_eq!(crate::shift_between(&before, &after), (0, chain));
    assert_eq!(crate::shift_between(&after, &before), (0, -chain));
}

/// A node added in an arm where it is dropped (`node.add` with `at`) stays there on the screen: the canvas follows the frame
/// of the arm, which parts from the chain as the structure grows, and the same way back at its undo (#755).
#[test]
fn a_node_added_in_an_arm_where_it_is_dropped_stays_there() {
    let (s, t) = ("s = core.neg(a)", "t = core.abs(a)");
    let free = arm_of(&[s, t], "");
    let layout = format!("{}{}", entry_from(&free, "s", (0, 0)), entry_from(&free, "t", (0, 40)));
    let before = arm_of(&[s, t], &layout);
    let arm = |drawing: &crate::Drawing| drawing.bodies[placed_named(drawing, "y").holds[0]].origin;
    for at in [(48, 160), (8, -40)] {
        let after = arm_of(&["k = core.add(a, a)", s, t], &format!("{layout}    node k at ({}, {})\n", at.0, at.1));
        let shift = crate::shift_between(&before, &after);
        let k = placed_named(&after, "k");
        let dropped = (arm(&before).0 + at.0 * 100, arm(&before).1 + at.1 * 100);
        assert_eq!((k.x - shift.0, k.y + k.over - shift.1), dropped, "at {at:?}: where it was dropped");
        let chain = placed_named(&after, "e3").y - placed_named(&before, "e3").y;
        assert_ne!(shift.1, chain, "at {at:?}: the arm parts from the chain");
        assert_eq!(crate::shift_between(&after, &before), (-shift.0, -shift.1), "at {at:?}: its undo");
    }
}

/// A node replaced by another free one is not a move, though as many nodes come as go; a structure drawn around it, which
/// its entry places, is a node added to the arm, which the canvas follows.
#[test]
fn a_node_replaced_in_an_arm_moves_the_canvas_with_its_place_alone() {
    let before = arm_of(&["s = core.neg(a)"], "");
    let surrounded = ["k = match c {", "    true => {", "        s = core.neg(a)", "        yield s", "    }", "    _ => yield 0.0", "}"];
    let arm = |drawing: &crate::Drawing| drawing.bodies[placed_named(drawing, "y").holds[0]].origin;
    let free = arm_of(&surrounded, "");
    let chain = placed_named(&free, "e3").y - placed_named(&before, "e3").y;
    assert_eq!(crate::shift_between(&before, &free), (0, chain));
    assert_eq!(crate::shift_between(&free, &before), (0, -chain));
    let drawn = arm_of(&surrounded, "    node k at (48, 160)\n");
    let chain = placed_named(&drawn, "e3").y - placed_named(&before, "e3").y;
    // Across too: the wires that rise to the header of the `handle` can widen the channel before it (5.2).
    let moved = (arm(&drawn).0 - arm(&before).0, arm(&drawn).1 - arm(&before).1);
    assert_ne!(chain, moved.1, "the arm parts from the chain");
    assert_eq!(crate::shift_between(&before, &drawn), moved);
    assert_eq!(crate::shift_between(&drawn, &before), (-moved.0, -moved.1));
}

/// A node dropped into an arm from the frame of the function (`node.reframe` with `at`) stays where it was dropped: the
/// canvas follows the frame it came into (#755).
#[test]
fn a_node_dropped_into_an_arm_stays_where_it_was_dropped() {
    let outside = OFF_THE_CHAIN.replace("    y = handle", "    u = core.neg(a)\n    y = handle");
    let inside = OFF_THE_CHAIN.replace("            s = core.add", "            u = core.neg(a)\n            s = core.add");
    let before = drawing_with_steps(&outside);
    let arm = |drawing: &crate::Drawing| drawing.bodies[placed_named(drawing, "t").body].origin;
    for at in [(8, 160), (16, -40)] {
        let after = drawing_with_steps(&format!("{inside}\nlayout {{\n    node u at ({}, {})\n}}\n", at.0, at.1));
        let shift = crate::shift_between(&before, &after);
        let u = placed_named(&after, "u");
        assert_eq!(u.body, placed_named(&after, "t").body);
        let dropped = (arm(&before).0 + at.0 * 100, arm(&before).1 + at.1 * 100);
        assert_eq!((u.x - shift.0, u.y + u.over - shift.1), dropped, "at {at:?}: where it was dropped");
        let chain = placed_named(&after, "e3").y - placed_named(&before, "e3").y;
        assert_ne!(shift.1, chain, "at {at:?}: the arm parts from the chain");
        // Free before the drop, it went from the arm with its place at the undo, which the canvas follows back.
        assert_eq!(crate::shift_between(&after, &before), (-shift.0, -shift.1), "at {at:?}: its undo");
    }
}

/// An arm that goes keys the arms after it again (`y:3` becomes `y:2`): their nodes neither came nor went, and an arm is
/// found again by its patterns, not its place, so the canvas follows what the most nodes share.
#[test]
fn an_arm_that_goes_moves_no_node_into_the_next() {
    let main = |arms: &str, layout: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn main(a: f64, n: i64, err: error = none) -> (y: f64, err: error) {{\n    e1 = step(err: err)\n    \
             y = match n {{\n{arms}        _ => {{\n            s = core.neg(a)\n            yield s\n        }}\n    }}\n    \
             e2 = step(err: e1)\n    e3 = step(err: e2)\n    err = step(err: e3)\n}}\n\nlayout {{\n    node s at (8, 40)\n{layout}}}\n"
        )
    };
    let tall = "        1 => {\n            k = core.abs(a)\n            yield k\n        }\n";
    let one = "        2 => yield a\n";
    let before = drawing_with_steps(&main(&format!("{tall}{one}"), "    node k at (8, 200)\n"));
    let after = drawing_with_steps(&main(one, ""));
    let chain = placed_named(&after, "e3").y - placed_named(&before, "e3").y;
    let arm = |drawing: &crate::Drawing| drawing.bodies[placed_named(drawing, "y").holds[1]].origin.1;
    assert_ne!(arm(&after) - arm(&before), chain, "the second arm of before is not the second of after");
    assert_eq!(crate::shift_between(&before, &after), (0, chain));
    assert_eq!(crate::shift_between(&after, &before), (0, -chain));
}

/// A node moved in the frame of the function stays where it was dropped, the first node of the error chain too, whose
/// axis the rest of the drawing follows (notation 2.1): the canvas follows the frame of the function (#755).
#[test]
fn a_node_moved_in_the_frame_of_the_function_stays_where_it_was_dropped() {
    let before = off_the_chain("");
    for name in ["e1", "e2", "y"] {
        for by in [16, 64, -40] {
            let after = off_the_chain(&entry_from(&before, name, (0, by)));
            let shift = crate::shift_between(&before, &after);
            let (was, now) = (placed_named(&before, name), placed_named(&after, name));
            assert_eq!((now.x - shift.0 - was.x, now.y - shift.1 - was.y), (0, by * 100), "{name} by {by}: where it was dropped");
            assert_eq!(crate::shift_between(&after, &before), (-shift.0, -shift.1), "{name} by {by}: its undo");
        }
    }
}

/// Two structures without a name in one arm: the label of the first changes the rank of the second, whose nodes stay.
#[test]
fn a_structure_that_gets_its_label_with_its_move_stays_where_it_was_dropped() {
    let matched = |label: &str, inner: &str| {
        [
            format!("{label}_ = match c {{"),
            "    true => {".into(),
            format!("        {inner}"),
            "        yield 1.0".into(),
            "    }".into(),
            "    _ => yield 0.0".into(),
            "}".into(),
        ]
    };
    let arm = |matches: &[[String; 7]], layout: &str| arm_of(&matches.concat().iter().map(String::as_str).collect::<Vec<_>>(), layout);
    let (p, q) = ("#p: _ = core.neg(a)", "#q: _ = core.abs(a)");
    let fixed = "    node #p at (40, 80)\n    node #q at (48, 120)\n";
    let before = arm(&[matched("", p), matched("", q)], fixed);
    let at = before.placed.iter().position(|placed| placed.line == 9).unwrap();
    let (x, y) = before.in_frame(at).unwrap();
    let after = arm(&[matched("", q), matched("#m: ", p)], &format!("{fixed}    node #m at ({}, {})\n", x / 100, y / 100 + 400));
    let low = placed_named(&after, "#m");
    let shift = crate::shift_between(&before, &after);
    assert_eq!((low.x - shift.0, low.y + low.over - shift.1), (before.placed[at].x, before.placed[at].y + before.placed[at].over + 40_000));
    assert_eq!(crate::shift_between(&after, &before), (-shift.0, -shift.1), "its undo");
}

/// The frame followed is that of the nodes moved: a node fixed where it stands (the setting "fix every node at the first
/// move") did not move, and nodes moved in two frames, or in that of the function, name no frame of a structure.
#[test]
fn the_canvas_follows_the_frame_of_the_nodes_moved_alone() {
    let before = off_the_chain("");
    let t = entry_from(&before, "t", (0, 64));
    let fixed: String = ["e1", "s"].iter().map(|name| entry_from(&before, name, (0, 0))).collect();
    let after = off_the_chain(&format!("{fixed}{t}"));
    let origin = |drawing: &crate::Drawing| drawing.bodies[placed_named(drawing, "t").body].origin.1;
    let moved = origin(&after) - origin(&before);
    let chain = placed_named(&after, "e2").y - placed_named(&before, "e2").y;
    assert!(chain > moved, "the structure parts from the chain under it");
    assert_eq!(crate::shift_between(&before, &after), (0, moved), "the others fixed in place");
    // The nodes of the chain have no entry: they are the most, and the screen follows them.
    let both = off_the_chain(&format!("{}{t}", entry_from(&before, "y", (16, 0))));
    let chain = placed_named(&both, "e3").y - placed_named(&before, "e3").y;
    assert_eq!(crate::shift_between(&before, &both), (0, chain), "nodes of two frames");
}

/// The pairs of nodes of one body whose boxes overlap, the frame that a structure grows upward included, leaving out
/// two that the file places (`LC7005` says so). Touching edges are not an overlap.
fn covered(drawing: &crate::Drawing) -> Vec<(String, String)> {
    let mut found = Vec::new();
    for (index, one) in drawing.placed.iter().enumerate() {
        for other in drawing.placed.iter().skip(index + 1) {
            let apart =
                one.x + one.width <= other.x || other.x + other.width <= one.x || one.y + one.height <= other.y || other.y + other.height <= one.y;
            if one.body == other.body && !apart && (one.at.is_none() || other.at.is_none()) {
                found.push((one.key.clone(), other.key.clone()));
            }
        }
    }
    found
}

/// #192, point 1: a node moved 60 up in a loop grows its frame upward, above the block of the loop; the free node
/// stacked above the loop in its column, the loop being on the error chain, moves up out of the way of that overhang,
/// rather than being covered.
#[test]
fn a_free_node_moves_up_out_of_the_way_of_a_frame_grown_upward() {
    let main = "labcraft 1

use core

fn main(a: f64, b: f64, err: error = none) -> (r: f64, s: f64, err: error) {
    s = core.add(a, b)
    r, e = loop
        carry v = a,
        carry e0 = err
    {
        w, e1 = step(v, err: e0)
        next v = w
        next e0 = e1
        until true
    }
    err = e
}
";
    let drawn = |main: &str| drawing_with(&[("main.lcf", main), ("step.lcf", STEP)]);
    let before = drawn(main);
    let found = |drawing: &crate::Drawing, key: &str| drawing.placed.iter().find(|placed| placed.key == key).cloned().unwrap();
    let (r, s) = (found(&before, "r"), found(&before, "s"));
    assert_eq!((r.over, r.x), (0, s.x), "one column");
    assert!(s.y + s.height <= r.y, "`s` above the loop");
    assert_eq!(covered(&before), [], "automatic");
    let after = drawn(&format!("{main}\nlayout {{\n    node w at (40, -60)\n}}\n"));
    let (r, s) = (found(&after, "r"), found(&after, "s"));
    assert!(r.over > 0, "the frame of the loop grows upward");
    // `s` is 24 above the risen frame (notation 2.1, the stacking of a column).
    assert_eq!(s.y + s.height + 2400, r.y);
    assert_eq!(covered(&after), [], "nothing under the risen frame");
}

/// #315: a node stacked above a loop whose frame grows upward is stacked above what it grows from the start, so that the
/// straightening (#279) lines its neighbours up on it. `x` and `z` are D primitives of one input, one size, the input of
/// `z` at the height of the output of `x` when their tops are level: `z` stands level with `x`, 24 above the risen frame
/// (notation 2.1, "The numbers"), and the wire `x → z` has one height.
#[test]
fn a_node_stacked_above_a_risen_frame_keeps_its_neighbours_in_line() {
    let main = "labcraft 1

use core
use time

/// A loop on the error chain, and a node stacked above it.
fn main(a: f64, b: f64, err: error = none) -> (y: f64, z: f64, err: error) {
    x = core.abs(b)
    y, e = loop carry v = a, carry e = err {
        w = core.neg(v)
        done = core.gt(w, 0.0)
        next e = time.wait(1 ms, err: e)
        next v = w
        until done
    }
    z = core.neg(x)
    err = e
}

layout {
    node w at (80, -30)
}
";
    let drawing = drawing_of(main);
    let found = |key: &str| drawing.placed.iter().find(|placed| placed.key == key).cloned().unwrap();
    let (x, y, z) = (found("x"), found("y"), found("z"));
    assert!(y.over > 0, "the frame of the loop grows upward");
    assert_eq!(x.x, y.x, "`x` in the column of the loop");
    assert_eq!(x.y + x.height + 2400, y.y, "`x` 24 above the risen frame");
    assert_eq!((z.y, z.height), (x.y, x.height));
    assert_eq!(heights_of(&drawing, "x").len(), 1, "{:?}", heights_of(&drawing, "x"));
    assert_eq!(covered(&drawing), []);
}

/// #315, with a node that the file places in the body of the loop, below it: the frame of the function grows upward to
/// hold `x` raised over the loop, and the positions of the file are still measured from the corner it has without the
/// node placed in the loop (notation 2.1, "A partial `layout` section"). So the loop stands where it stands when `w` is
/// not placed, measured from that corner, `q` where the file puts it, clear of the loop; and the wire `x → z` is
/// straight.
#[test]
fn a_frame_grown_upward_keeps_the_corner_of_the_frame_around_it() {
    let main = "labcraft 1

use core
use time

/// A loop on the error chain, a node stacked above it, and a node placed below it.
fn main(a: f64, b: f64, err: error = none) -> (y: f64, z: f64, q: f64, err: error) {
    x = core.abs(b)
    y, e = loop carry v = a, carry e = err {
        w = core.neg(v)
        done = core.gt(w, 0.0)
        next e = time.wait(1 ms, err: e)
        next v = w
        until done
    }
    z = core.neg(x)
    q = core.neg(a)
    err = e
}
";
    let index = |drawing: &crate::Drawing, key: &str| drawing.placed.iter().position(|placed| placed.key == key).unwrap();
    let without = drawing_of(&format!("{main}\nlayout {{\n    node q at (120, 330)\n}}\n"));
    let with = drawing_of(&format!("{main}\nlayout {{\n    node w at (80, -30)\n    node q at (120, 330)\n}}\n"));
    let loop_of = |drawing: &crate::Drawing| drawing.placed[index(drawing, "y")].clone();
    assert_eq!(loop_of(&without).over, 0);
    assert!(loop_of(&with).over > 0, "the frame of the loop grows upward");
    assert_eq!(with.in_frame(index(&with, "q")), Some((12000, 33000)));
    assert_eq!(with.in_frame(index(&with, "y")), without.in_frame(index(&without, "y")));
    assert_eq!(covered(&with), []);
    let (x, z) = (&with.placed[index(&with, "x")], &with.placed[index(&with, "z")]);
    assert_eq!((z.y, z.height), (x.y, x.height));
    assert_eq!(heights_of(&with, "x").len(), 1, "{:?}", heights_of(&with, "x"));
}

/// The points of every wire of `value`, in the coordinates of the drawing.
fn points_of(drawing: &crate::Drawing, value: &str) -> Vec<(i64, i64)> {
    drawing
        .groups
        .iter()
        .filter(|group| group.wire.as_ref().is_some_and(|wire| wire.value == value))
        .flat_map(|group| branches(group).into_iter().flatten().copied())
        .collect()
}

/// Whether `point` lies in the frame of `body` below its header, its edges included.
fn in_body(drawing: &crate::Drawing, body: usize, (x, y): (i64, i64)) -> bool {
    let frame = &drawing.bodies[body];
    let (left, top, width, height) = frame.frame;
    left <= x && x <= left + width && top + frame.header <= y && y <= top + height
}

/// The function of #653: a loop on the error chain, a node stacked above it.
const LOOP_653: &str = "labcraft 1

use core
use time

/// A loop on the error chain, and a node stacked above it.
fn main(a: f64, b: f64, err: error = none) -> (y: f64, z: f64, err: error) {
    x = core.abs(b)
    y, e = loop carry v = a, carry e = err {
        w = core.neg(v)
        done = core.gt(w, 0.0)
        next e = time.wait(1 ms, err: e)
        next v = w
        until done
    }
    z = core.neg(x)
    err = e
}
";

/// #653: the waypoints of a `via` are in the frame of the wire, from its origin (spec 11), and a wire enters a structure
/// only through its terminals and its notches (notation 2.2): a `via` above the corner of the body of a loop grows its
/// frame upward, as a node placed there does, and the wire `w → done` keeps to it. The route goes through the two
/// points of the file, 130 and 170 right of the origin, 60 above it; `x`, stacked above the loop, stands 24 above the
/// frame that rose (notation 2.1, "The numbers"), so the wire `x → z` passes over it, not across the wire of `w`.
#[test]
fn a_via_above_the_body_of_a_loop_stays_in_its_frame() {
    let drawing = drawing_of(&format!("{LOOP_653}\nlayout {{\n    wire w -> done via (130, -60) (170, -60)\n}}\n"));
    let found = |key: &str| drawing.placed.iter().find(|placed| placed.key == key).cloned().unwrap();
    let (x, y) = (found("x"), found("y"));
    let body = y.holds[0];
    let origin = drawing.bodies[body].origin;
    assert!(y.over > 0, "the frame of the loop grows upward");
    let points = points_of(&drawing, "w");
    for waypoint in [(13000, -6000), (17000, -6000)] {
        assert!(points.contains(&(origin.0 + waypoint.0, origin.1 + waypoint.1)), "{waypoint:?} in {points:?}");
    }
    let outside: Vec<&(i64, i64)> = points.iter().filter(|&&point| !in_body(&drawing, body, point)).collect();
    assert_eq!(outside, Vec::<&(i64, i64)>::new(), "{:?}", drawing.bodies[body].frame);
    assert_eq!(x.y + x.height + 2400, y.y, "`x` 24 above the risen frame");
    assert_eq!(covered(&drawing), []);
}

/// #653, in an arm of a `match` unfolded: a `via` above the corner of the arm grows it upward, the wire keeps to its
/// frame (spec 11, notation 2.2), and the arm above it moves up, 16 above it (notation 2.1, "A partial `layout` section";
/// 2.1, "The numbers": arms 16 apart).
#[test]
fn a_via_above_an_arm_stays_in_its_frame() {
    let main = "labcraft 1

use core

fn main(x: f64, c: i32) -> (v: f64) {
    v = match c {
        1 => yield 1.0
        _ => {
            w = core.neg(x)
            n = core.abs(w)
            yield n
        }
    }
}

layout {
    wire w -> n via (72, -40) (80, -40)
}
";
    let drawing = drawing_of(main);
    let structure = drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap();
    let (first, second) = (drawing.placed[structure].holds[0], drawing.placed[structure].holds[1]);
    let origin = drawing.bodies[second].origin;
    let points = points_of(&drawing, "w");
    for waypoint in [(7200, -4000), (8000, -4000)] {
        assert!(points.contains(&(origin.0 + waypoint.0, origin.1 + waypoint.1)), "{waypoint:?} in {points:?}");
    }
    let outside: Vec<&(i64, i64)> = points.iter().filter(|&&point| !in_body(&drawing, second, point)).collect();
    assert_eq!(outside, Vec::<&(i64, i64)>::new(), "{:?}", drawing.bodies[second].frame);
    let (above, below) = (drawing.bodies[first].frame, drawing.bodies[second].frame);
    assert_eq!(above.1 + above.3 + 1600, below.1, "the first arm 16 above the second, which rose");
    assert_eq!(covered(&drawing), []);
}

/// #653, below the body: a waypoint 300 below the origin of the loop's body, lower than what the body holds, makes its
/// frame grow down (notation 2.2): 8 below it, then the margin of 16 (notation 2.1, "The numbers"), 324, then on the grid
/// of the tracks, 8 (decision of the owner, 2026-11-22): the frame ends 328 below its origin. It grows no higher.
#[test]
fn a_via_below_the_body_of_a_loop_grows_its_frame_down() {
    let without = drawing_of(LOOP_653);
    let drawing = drawing_of(&format!("{LOOP_653}\nlayout {{\n    wire w -> done via (130, 300)\n}}\n"));
    let body = |drawing: &crate::Drawing| drawing.bodies[drawing.placed.iter().find(|placed| placed.key == "y").unwrap().holds[0]].clone();
    let (frame, origin) = (body(&drawing).frame, body(&drawing).origin);
    assert!(body(&without).frame.3 < 32800, "lower than what the body holds");
    assert_eq!(frame.1 + frame.3, origin.1 + 32800);
    assert_eq!(frame.1, origin.1, "no higher");
}

/// #653, right of the body: a waypoint 600 right of the origin of the loop's body, further right than what the body
/// holds, makes its frame grow to the right (notation 2.2): 8 right of it, then the names of its terminals on the right,
/// 12 from the edge to a name (`place.label_start`), the widest name, `next v` or `next e`, 6 cells of 1233/2048 of 10
/// (notation 2.3), 36.1, and 8 after it, 664.1, then up to the grid of 8: the frame is 672 wide.
#[test]
fn a_via_right_of_the_body_of_a_loop_grows_its_frame_to_the_right() {
    let without = drawing_of(LOOP_653);
    let drawing = drawing_of(&format!("{LOOP_653}\nlayout {{\n    wire w -> done via (600, 100)\n}}\n"));
    let body = |drawing: &crate::Drawing| drawing.bodies[drawing.placed.iter().find(|placed| placed.key == "y").unwrap().holds[0]].clone();
    assert!(body(&without).frame.2 < 67200, "narrower than the waypoint");
    let (frame, origin) = (body(&drawing).frame, body(&drawing).origin);
    assert_eq!((frame.0, frame.2), (origin.0, 67200));
}

/// #679, the case of the issue: a waypoint 600 right of the origin of the loop's body and 300 below it, right of the
/// reader and below both ends, stays in the route, which goes down to it and back along the same line (notation 2.2,
/// decision of the owner, 2026-12-21). The frame holds it as before (#653): 8 below it, then the margin of 16, 324, on
/// the grid of the tracks, 328 below its origin; across, 8 right of it, then 12, `next v` or `next e`, 36.1, and 8,
/// 664.1, up to the grid of 8, 672. Every point of the route is inside the frame.
#[test]
fn a_via_that_the_route_comes_back_from_stays_in_the_body_of_a_loop() {
    let drawing = drawing_of(&format!("{LOOP_653}\nlayout {{\n    wire w -> done via (600, 300)\n}}\n"));
    let body = drawing.placed.iter().find(|placed| placed.key == "y").unwrap().holds[0];
    let (frame, origin) = (drawing.bodies[body].frame, drawing.bodies[body].origin);
    assert_eq!((frame.0, frame.2, frame.1 + frame.3), (origin.0, 67200, origin.1 + 32800));
    let points = points_of(&drawing, "w");
    assert!(points.contains(&(origin.0 + 60000, origin.1 + 30000)), "{points:?}");
    let outside: Vec<&(i64, i64)> = points.iter().filter(|&&point| !in_body(&drawing, body, point)).collect();
    assert_eq!(outside, Vec::<&(i64, i64)>::new(), "{frame:?}");
}

/// #679, the case of its comment: a bend clicked below both ends of a wire, `via (100, 160)` in the frame of the function.
/// The route goes across from its source to 100 right of the origin, down to the bend, back up that vertical to the
/// height of the reader, then across to it (notation 2.2): five points, the bend the third, as the wire by clicks shows
/// it (2.7, `route::through_points`).
#[test]
fn a_bend_below_both_ends_of_a_wire_stays_in_its_route() {
    let main = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    y = core.neg(x)
}

layout {
    frame size (400, 300)
    wire x -> y via (100, 160)
}
";
    let drawing = drawing_of(main);
    let origin = drawing.bodies[0].origin;
    let found = branches(wire_of(&drawing, "x"));
    assert_eq!(found.len(), 1, "{found:?}");
    let branch = found[0];
    let bend = (origin.0 + 10000, origin.1 + 16000);
    assert_eq!(branch.len(), 5, "{branch:?}");
    let (source, reader) = (branch[0], branch[4]);
    assert_eq!(&branch[1..4], &[(bend.0, source.1), bend, (bend.0, reader.1)], "{branch:?}");
}

/// The function of #681: two nodes in a row, with no error chain.
const ROW_681: &str = "labcraft 1

use core

fn main(a: f64) -> (y: f64) {
    w = core.neg(a)
    y = core.abs(w)
}
";

/// That the route of `w` goes through `waypoints`, from the origin of the frame of the function, and stays in that frame.
fn the_route_of_w_keeps_to_the_frame_of_the_function(drawing: &crate::Drawing, waypoints: &[(i64, i64)]) {
    let (frame, origin) = (drawing.bodies[0].frame, drawing.bodies[0].origin);
    let points = points_of(drawing, "w");
    for waypoint in waypoints {
        assert!(points.contains(&(origin.0 + waypoint.0, origin.1 + waypoint.1)), "{waypoint:?} in {points:?}");
    }
    let outside: Vec<&(i64, i64)> = points.iter().filter(|&&point| !in_body(drawing, 0, point)).collect();
    assert_eq!(outside, Vec::<&(i64, i64)>::new(), "{frame:?}");
}

/// #681: the frame of the function holds the waypoints of its vias as the frame of a structure does (notation 2.2): a
/// waypoint 200 above its origin makes it grow upward, keeping its origin, as a node placed there does (2.1). Above the
/// waypoint, the room of a wire name, 24 (`wire.track_room`), then the margin of 16 and the header of 24 (2.1, "The
/// numbers"): the frame starts 264 above its origin, and is 264 higher. On the right, 8 past the waypoint at 140, then the
/// names of its terminals: 16 to the name, past the square, `y`, one cell of 1233/2048 of 10 (notation 2.3), 6.02,
/// and 8 after it, 178.02, up to the grid of 8, 184: the frame is at least 184 wide. Every point of the route is inside it.
#[test]
fn a_via_above_the_frame_of_the_function_grows_it_upward() {
    let without = drawing_of(ROW_681);
    let with = drawing_of(&format!("{ROW_681}\nlayout {{\n    wire w -> y via (100, -200) (140, -200)\n}}\n"));
    let (frame, origin) = (with.bodies[0].frame, with.bodies[0].origin);
    assert_eq!((frame.0, frame.1), (origin.0, origin.1 - 26400), "grown upward from its origin");
    assert_eq!(frame.3, without.bodies[0].frame.3 + 26400);
    assert_eq!(frame.2, without.bodies[0].frame.2.max(18400));
    the_route_of_w_keeps_to_the_frame_of_the_function(&with, &[(10000, -20000), (14000, -20000)]);
}

/// #681, an open wire (spec 11): the frame of the function holds its bends as it holds those of a wire (notation 2.2). A
/// bend 200 above the origin raises it by 264, as above; its end, 60 below the origin, 3 for half its terminal and 16
/// of margin, 79, stays inside the 84 that the frame had: it is 264 higher, from its origin.
#[test]
fn the_bend_of_an_open_wire_above_the_frame_of_the_function_grows_it_upward() {
    let without = drawing_of(ROW_681);
    let open = format!("{ROW_681}\nlayout {{\n    wire w -> ? via (100, -200) at (140, 60)\n}}\n");
    let with = drawing_that_says(&[("main.lcf", &open)], &["LC5025"]);
    let (frame, origin) = (with.bodies[0].frame, with.bodies[0].origin);
    assert_eq!(without.bodies[0].frame.3, 8400);
    assert_eq!((frame.0, frame.1, frame.3), (origin.0, origin.1 - 26400, 8400 + 26400));
}

/// #681, below and right of the frame of the function: waypoints 600 and 640 right of its origin, 300 below it, make it
/// grow down and to the right (notation 2.2), as the frame of a structure. Down, 8 below them, then the margin of 16 (2.1,
/// "The numbers"): 324, the frame of the function not being on the grid of the tracks. Across, 8 right of the last, then
/// 12, `y`, 6.02, and 8 (as above), 674.02, up to the grid of 8: 680. It grows no higher. The route goes through both
/// points, inside the frame.
#[test]
fn a_via_below_and_right_of_the_frame_of_the_function_grows_it() {
    let drawing = drawing_of(&format!("{ROW_681}\nlayout {{\n    wire w -> y via (600, 300) (640, 300)\n}}\n"));
    let (frame, origin) = (drawing.bodies[0].frame, drawing.bodies[0].origin);
    assert_eq!(frame, (origin.0, origin.1, 68000, 32400));
    the_route_of_w_keeps_to_the_frame_of_the_function(&drawing, &[(60000, 30000), (64000, 30000)]);
}

/// The function of #685: the loop of #653, its `time.wait` with a label, and a layout that places `w`, `wait` and `done`.
const RISE_685: &str = "labcraft 1

use core
use time

fn main(a: f64, b: f64, err: error = none) -> (y: f64, z: f64, err: error) {
    x = core.abs(b)
    y, e = loop carry v = a, carry e = err {
        w = core.neg(v)
        done = core.gt(w, 0.0)
        #wait: next e = time.wait(1 ms, err: e)
        next v = w
        until done
    }
    z = core.neg(x)
    err = e
}

layout {
    node #wait at (112, 96)
    node done at (192, 80)
    node w at (88, 80)
";

/// #685: the free segments of a wire go round the label of a node as round its block; only a segment that the file fixes
/// may cross it, and the label never moves (notation 3.2, decision of the owner, 2026-12-21). Worked out by hand, in units
/// of the frame of the loop: `wait` placed at (112, 96), its label `#wait:` 6 cells of 1233/2048 of 10 (notation 2.3),
/// 36.12 wide, from 112 to 148.12, and a line of 2384/2048 of 10, 11.64 high, whose bottom is 4 above the block: from
/// 80.36 to 92 (in hundredths, 11 200 to 14 812 and 8 036 to 9 200). The waypoints of `w → done`: (108, 88), on the wire of `w` to `next v`, its junction (notation 2.4), then
/// (130, -16) and (170, 88). From the first to the second, across then down would run at 88 from 108 to 130, over the
/// label: the wire goes up at 108, 4 left of it, to -16, then across past the second to 170, and down to 88, the height
/// of `done`, which it reaches across. Two waypoints in line fix the segment between them: through (108, 88) and (160, 88),
/// the wire runs at 88 over the label, which stays where it is.
#[test]
fn a_free_segment_goes_round_the_label_of_a_node() {
    let label = ((11_200, 14_812), (8_036, 9_200));
    let meets = |path: &[(i64, i64)], origin: (i64, i64)| {
        path.windows(2).any(|pair| {
            let (a, b) = ((pair[0].0 - origin.0, pair[0].1 - origin.1), (pair[1].0 - origin.0, pair[1].1 - origin.1));
            a.0.min(b.0) <= label.0.1 && label.0.0 <= a.0.max(b.0) && a.1.min(b.1) <= label.1.1 && label.1.0 <= a.1.max(b.1)
        })
    };
    let to_done = |drawing: &crate::Drawing| -> ((i64, i64), Vec<(i64, i64)>) {
        let group = drawing.groups.iter().find(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "w")).unwrap();
        let wire = group.wire.as_ref().unwrap();
        let path = wire.readers.iter().find(|(form, _)| form.as_deref().is_some_and(|form| form.starts_with("done"))).unwrap().1.clone();
        (drawing.bodies[wire.body].origin, path)
    };
    let drawing = drawing_of(&format!("{RISE_685}    wire w -> done via (108, 88) (130, -16) (170, 88)\n}}\n"));
    let (origin, path) = to_done(&drawing);
    let corners: Vec<(i64, i64)> = path.iter().map(|&(x, y)| ((x - origin.0) / 100, (y - origin.1) / 100)).collect();
    let at = corners.iter().position(|&point| point == (108, 88)).unwrap_or_else(|| panic!("{corners:?}"));
    assert_eq!(corners[at..corners.len() - 1], [(108, 88), (108, -16), (170, -16), (170, 88)], "{corners:?}");
    assert!(!meets(&path, origin), "{corners:?}");
    let wait = drawing.placed.iter().position(|placed| placed.name == "#wait").unwrap();
    assert_eq!(drawing.in_frame(wait), Some((11_200, 9_600)), "where the file places it");
    let fixed = drawing_of(&format!("{RISE_685}    wire w -> done via (108, 88) (160, 88)\n}}\n"));
    let (origin, path) = to_done(&fixed);
    assert!(path.iter().all(|&(_, y)| y - origin.1 == 8_800), "{path:?}");
    assert!(meets(&path, origin), "{path:?}");
}

/// #834: the end of an open wire is reached as a waypoint is, by the free corner (notation 2.2, 2.7), as the wire by
/// clicks showed it before the double-click. In the loop of #685, `w -> ?` through (108, 88), at the height of the
/// output of `w`, which it reaches across, then to its end at (130, -16): across then down would run at 88 from 108 to
/// 130, over the label of `#wait` (112 to 148.12, 80.36 to 92, above); down then across crosses nothing. The line goes up
/// at 108 to -16, then across to its end.
#[test]
fn the_end_of_an_open_wire_takes_the_corner_of_a_waypoint() {
    let text = format!("{RISE_685}    wire w -> ? via (108, 88) at (130, -16)\n}}\n");
    let drawing = drawing_that_says(&[("main.lcf", &text)], &["LC5025"]);
    let open = |group: &&crate::Group| group.wire.as_ref().is_some_and(|wire| wire.value == "w") && !group.open_line().is_empty();
    let group = drawing.groups.iter().find(open).unwrap();
    let origin = drawing.bodies[group.wire.as_ref().unwrap().body].origin;
    let line: Vec<(i64, i64)> = group.open_line().iter().map(|&(x, y)| ((x - origin.0) / 100, (y - origin.1) / 100)).collect();
    let at = line.iter().position(|&point| point == (108, 88)).unwrap_or_else(|| panic!("{line:?}"));
    assert_eq!(line[at..], [(108, 88), (108, -16), (130, -16)], "{line:?}");
}

/// #853: an open wire whose first waypoint lies on a wire of its value is a branch of it (notation 2.4). In the loop of
/// #685, the wire of `w` comes down at 160 from 64 to `done`; `w -> ? via (160, 72) at (200, 120)` starts at (160, 72), its
/// junction, with a junction point there, and turns from it as from the end of that trunk, which comes down: across then
/// down would run down at 200 through the block of `done` (192 to 208, 80 to 112), down then across crosses nothing. From
/// its source it would come up at 160 to (160, 72) and go across at 72, through `done`.
#[test]
fn an_open_branch_starts_at_its_junction() {
    let text = format!("{RISE_685}    wire w -> ? via (160, 72) at (200, 120)\n}}\n");
    let drawing = drawing_that_says(&[("main.lcf", &text)], &["LC5025"]);
    let open = |group: &&crate::Group| group.wire.as_ref().is_some_and(|wire| wire.value == "w") && !group.open_line().is_empty();
    let group = drawing.groups.iter().find(open).unwrap();
    let origin = drawing.bodies[group.wire.as_ref().unwrap().body].origin;
    let line: Vec<(i64, i64)> = group.open_line().iter().map(|&(x, y)| ((x - origin.0) / 100, (y - origin.1) / 100)).collect();
    assert_eq!(line, [(160, 72), (160, 120), (200, 120)]);
    let junction = (origin.0 + 16_000, origin.1 + 7_200);
    assert!(group.shapes.iter().any(|shape| matches!(shape, Shape::Circle { x, y, radius: 300, .. } if (*x, *y) == junction)), "{:?}", group.shapes);
}

/// A node of the chain that the file moves away, up and to the right, in a loop, leaves the free node that stood above it
/// where it was: nothing is in its way any more (notation 2.1, the others move apart only as far as needed). In the
/// frame of the function, the axis would follow it (notation 2.1): a loop, whose axis stays.
#[test]
fn a_free_node_stays_when_the_chain_node_below_it_moves_away() {
    let main = "labcraft 1

use core

fn main(a: f64, b: f64, err: error = none) -> (r: f64, err: error) {
    r, e = loop
        carry v = a,
        carry e0 = err
    {
        s = core.add(v, b)
        w, e1 = step(v, err: e0)
        t = core.add(s, w)
        next v = t
        next e0 = e1
        until true
    }
    err = e
}
";
    let drawn = |main: &str| drawing_with(&[("main.lcf", main), ("step.lcf", STEP)]);
    let in_frame =
        |drawing: &crate::Drawing, key: &str| drawing.in_frame(drawing.placed.iter().position(|placed| placed.key.ends_with(key)).unwrap()).unwrap();
    let before = drawn(main);
    let after = drawn(&format!("{main}\nlayout {{\n    node w at (400, -200)\n}}\n"));
    assert_eq!(in_frame(&after, "/s"), in_frame(&before, "/s"));
}

/// #192, point 2: in a `match` unfolded, an arm that grows upward keeps its origin (spec 11), and pushes the arm above
/// it and the header up: a node moved 60 up shows 60 up, from the structure as from its frame.
#[test]
fn an_unfolded_arm_that_grows_upward_keeps_its_origin() {
    let main = "labcraft 1

use core

fn main(x: f64, c: i32) -> (v: f64) {
    v = match c {
        1 => yield 1.0
        _ => {
            w = core.neg(x)
            yield w
        }
    }
}
";
    let structure_of = |drawing: &crate::Drawing| drawing.placed.iter().position(|placed| !placed.holds.is_empty()).unwrap();
    let parts = |drawing: &crate::Drawing| {
        let structure = structure_of(drawing);
        let corner = (drawing.placed[structure].x, drawing.placed[structure].y + drawing.placed[structure].over);
        let arms: Vec<&crate::BodyDrawn> = drawing.bodies.iter().filter(|body| body.owner == Some(structure)).collect();
        let w = drawing.placed.iter().position(|placed| placed.key.ends_with('w')).unwrap();
        let from_structure = |(x, y): (i64, i64)| (x - corner.0, y - corner.1);
        let w_at = (drawing.placed[w].x, drawing.placed[w].y);
        (
            drawing.in_frame(w).unwrap(),
            from_structure(w_at),
            arms.iter().map(|arm| from_structure(arm.origin)).collect::<Vec<_>>(),
            arms.iter().map(|arm| arm.frame).collect::<Vec<_>>(),
        )
    };
    let (in_frame, from_structure, origins, _) = parts(&drawing_of(main));
    let (x, y) = (in_frame.0 / 100, in_frame.1 / 100 - 60);
    let moved = drawing_of(&format!("{main}\nlayout {{\n    node w at ({x}, {y})\n}}\n"));
    let (in_frame_after, from_structure_after, origins_after, frames) = parts(&moved);
    assert!(y * 100 < 0, "the node goes above the corner of its arm: {y}");
    assert_eq!(in_frame_after, (x * 100, y * 100));
    // The second arm keeps its origin, from the corner of the block of the structure; its node moved by the move alone.
    assert_eq!(origins_after[1], origins[1]);
    // (Across, the entry rounds it to a whole unit.)
    assert_eq!(from_structure_after, (from_structure.0 + x * 100 - in_frame.0, from_structure.1 - 6000));
    // The first arm went up, 16 above the risen frame of the second (spec 11, the gap between unfolded arms).
    let (first, second) = (frames[0], frames[1]);
    assert_eq!(first.1 + first.3 + 1600, second.1);
    assert!(origins_after[0].1 < origins[0].1);
    assert_eq!(covered(&moved), []);
    // The selector stays at the level of the header, which went up: 12 below the top of the frame drawn, the middle of
    // a header of 24 (notation 5.2).
    let selector = |drawing: &crate::Drawing| {
        let structure = structure_of(drawing);
        let top = drawing.placed[structure].y;
        drawing.ports.iter().filter(|port| port.placed == Some(structure) && port.input).map(|port| port.y - top).min().unwrap()
    };
    assert_eq!((selector(&drawing_of(main)), selector(&moved)), (1200, 1200));
}

/// A terminal of the frame that several wires reach or leave is the port of the first of them, in the order of the body
/// (#260): `y` bound twice, by `a` then by `b`, holds the wire of `a`; `a`, read twice, is read.
#[test]
fn a_terminal_of_the_frame_is_the_port_of_its_first_wire() {
    let text = "labcraft 1\n\nfn main(a: f64, b: f64) -> (y: f64, z: f64) {\n    y = a\n    y = b\n    z = a\n}\n";
    let (checked, names) = checked(&[("main.lcf", text)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!("not drawn")
    };
    let port = |name: &str| drawing.ports.iter().find(|port| port.frame && port.name == name).unwrap_or_else(|| panic!("no port {name}"));
    let output = port("output y");
    assert_eq!((output.value.as_str(), &output.holds), ("a", &crate::shape::Holds::Wire));
    assert!(port("a").read);
}

const PASSES_AN_ELEMENT: &str =
    "labcraft 1\n\nfn top() -> (reads: i32) {\n    reads = wait_for(stop: halt)\n}\n\npanel {\n    control halt: button\n}\n";
const TAKES_AN_ELEMENT: &str =
    "labcraft 1\n\nuse ui\n\nfn wait_for(stop: element bool, n: i32 = 1) -> (reads: i32) {\n    pressed = ui.get(stop)\n    reads = n\n}\n";

/// Notation 3.1 and spec 10.1: the frame terminal of an element parameter is the mark of an element, not an input, and the
/// argument of such a parameter is a tag with the name of the element, with no wire to it.
#[test]
fn an_element_parameter_has_a_mark_at_the_frame_and_a_tag_and_no_wire_at_a_call() {
    let (checked, names) = checked(&[("top.lcf", PASSES_AN_ELEMENT), ("wait_for.lcf", TAKES_AN_ELEMENT)]);
    // The callee: `stop` is an element terminal, `n` an input.
    let callee = graph(&checked, &names, "wait_for.lcf");
    let edges: Vec<(&str, crate::graph::Edge)> =
        callee.bodies[0].left.iter().map(|terminal| (terminal.terminal.name.as_str(), terminal.edge)).collect();
    assert_eq!(edges, [("stop", crate::graph::Edge::Element), ("n", crate::graph::Edge::Input)]);
    // The caller: the argument of `stop` carries the element, the argument of nothing else does.
    let caller = graph(&checked, &names, "top.lcf");
    let call = caller.nodes.iter().position(|node| matches!(&node.kind, Kind::Call { qualified, .. } if qualified == "wait_for")).unwrap();
    let inputs = &caller.nodes[call].inputs;
    let tagged: Vec<(&str, Option<&str>)> = inputs.iter().map(|input| (input.name.as_str(), input.seldom().element.as_deref())).collect();
    assert_eq!(tagged[0], ("stop", Some("halt")));
    assert!(tagged[1..].iter().all(|(_, element)| element.is_none()), "{tagged:?}");
    // No wire ends at the terminal of the element.
    let wired =
        caller.bodies[0].wires.iter().any(|wire| matches!(wire.to, crate::graph::End::Node { node, terminal } if node == call && terminal == 0));
    assert!(!wired);
    // Nor does the SVG draw one: no wire is named for the element, and none goes to it.
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "top.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    let text = svg(&drawing, crate::Theme::Light);
    assert!(!text.contains("data-wire=\"halt\"") && !text.contains("data-wire=\"stop\""), "{text}");
    assert!(drawing.groups.iter().filter_map(|group| group.wire.as_ref()).all(|wire| wire.to.iter().all(|to| !to.ends_with(".stop"))));
}

const NAMES_ELEMENTS: &str = "labcraft 1\n\nuse ui\n\nfn top(go: element bool) -> (reads: i32) {\n    reads = wait_for(stop: halt)\n    put = ui.set(count, reads)\n}\n\npanel {\n    control halt: button\n    indicator lamp: led\n    indicator count: numeric\n    indicator level: numeric\n}\n";

/// #525 (notation 2.6, spec 10.1): what the function can name, its panel then its element parameters, and the inputs that
/// name an element with the ones that fit each. Worked out by hand from spec 10 and 10.1: `halt` is a `button`, a `bool`
/// (rule 2); `lamp` is a `led`, which shows a `bool` or an enumeration, read and written by nothing, so no type is known;
/// `count` is an `i32`, what its `ui.set` writes; `level`, a `numeric` that nothing reads or writes, has no type; `go` is
/// `element bool`. The argument of `stop: element bool` takes a `bool` shown by a kind that shows it, or an element that says
/// no type, which takes it (rule 4): `halt`, `lamp`, `level` and `go`, not `count`. The element of
/// a `ui.set` takes any (decision of the owner, 2026-12-05).
#[test]
fn the_inputs_that_name_an_element_list_the_elements_that_fit() {
    let (checked, names) = checked(&[("top.lcf", NAMES_ELEMENTS), ("wait_for.lcf", TAKES_AN_ELEMENT)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "top.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    let nameable: Vec<(&str, &str, &str)> =
        drawing.nameable.iter().map(|found| (found.name.as_str(), found.ty.as_str(), found.kind.as_str())).collect();
    // No indicator is a source; a control is, and an element parameter (R-23).
    assert_eq!(drawing.nameable.iter().filter(|found| found.is_source()).map(|found| found.name.as_str()).collect::<Vec<_>>(), ["halt", "go"]);
    assert_eq!(
        nameable,
        [("halt", "bool", "button"), ("lamp", "", "led"), ("count", "i32", "numeric"), ("level", "", "numeric"), ("go", "bool", "")]
    );
    let fits = |input: &crate::ElementInput| input.fits.map(|at| drawing.element_fits[at].as_slice());
    type Row<'a> = (&'a str, bool, &'a str, &'a str, Option<&'a [bool]>);
    let inputs: Vec<Row<'_>> = drawing
        .element_inputs
        .iter()
        .map(|input| (input.to.as_str(), input.port.is_some(), input.named.as_str(), input.ty.as_str(), fits(input)))
        .collect();
    // `ui.set` takes any: no list of what fits.
    assert_eq!(inputs, [("reads.stop", true, "halt", "bool", Some(&[true, true, false, true, true][..])), ("put.element", false, "count", "", None)]);
    let port = drawing.element_inputs[0].port.unwrap();
    assert_eq!(drawing.ports[port].name, "reads.stop");
}

/// R-1: what the imports of the file bind, the first segment of each `use`, once for `a` and `a.b`; on a drawing where no
/// node names an element.
#[test]
fn the_names_that_the_imports_bind_are_on_the_drawing() {
    let main = "labcraft 1\n\nuse a\nuse a.b\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.neg(x)\n}\n";
    let library = "labcraft 1\n\nfn g() -> () {}\n";
    let drawing = drawing_with(&[("main.lcf", main), ("a/g.lcf", library), ("a/b/g.lcf", library)]);
    assert_eq!(drawing.imported.iter().map(String::as_str).collect::<Vec<_>>(), ["a", "core"]);
}

/// R-1: the types of the library of the file that show what they hold, not an opaque type, nor an alias of one, nor a type of
/// another library.
#[test]
fn the_types_whose_names_no_value_takes_are_on_the_drawing() {
    let files = [
        ("main.lcf", "labcraft 1\n\nuse a\n\nfn main(x: f64) -> (y: f64) {\n    y = x\n}\n"),
        ("mode.lct", "labcraft 1\n\ntype mode = enum { Fast, Slow }\n"),
        ("level.lct", "labcraft 1\n\ntype level = f64\n"),
        ("port.lct", "labcraft 1\n\ntype port = opaque\n"),
        ("link.lct", "labcraft 1\n\ntype link = port\n"),
        ("a/gate.lct", "labcraft 1\n\ntype gate = enum { Open, Shut }\n"),
    ];
    let drawing = drawing_with(&files);
    assert_eq!(drawing.refused_types.iter().map(String::as_str).collect::<Vec<_>>(), ["level", "mode"]);
}

/// N-14: the names that a line binds and that the drawing does not show, in any body: a new name for a value that nothing
/// reads (`alone`, `inner`) or that only an `after:` reads (`waited`), the name of a line with an error (`wrong`), a label
/// beside a name (`pause`). An input shows the name that it reads (`seen`), and a node the label of a line without a name
/// (`last_one`).
#[test]
fn the_names_that_the_drawing_does_not_show_are_on_it() {
    let main = "labcraft 1\n\nuse time\n\nfn main(on: bool, w: duration) -> (err: error) {\n    alone = w\n    seen = w\n    waited = w\n    \
                wrong = nowhere\n    #pause: e1 = time.wait(seen, after: waited)\n    err = match on {\n        true => {\n            \
                inner = w\n            e2 = time.wait(1 s, err: e1)\n            #last_one: time.wait(1 s, err: e2)\n            \
                yield e2\n        }\n        false => yield e1\n    }\n}\n";
    let drawing = drawing_that_says(&[("main.lcf", main)], &["LC2001", "LC4101"]);
    assert_eq!(drawing.unshown_names.iter().map(String::as_str).collect::<Vec<_>>(), ["alone", "inner", "pause", "waited"]);
}

/// A queue made and used by two loops, and a notifier: the program of the tests of the channels (notation 4.1).
const CHANNELS: &str = "labcraft 1\n\nuse notifier\nuse queue\n\n/// Two channels.\nfn main(x: f64) -> (y: f64, z: f64, err: error) {\n    q, e1 = queue.new<f64>(capacity: 4)\n    e2 = queue.enqueue(q, x, err: e1)\n    y, e3 = queue.dequeue(q, err: e2)\n    err = queue.close(q, err: e3)\n    n = notifier.new(initial: x)\n    z = notifier.latest(n)\n}\n";

/// The wires of `value` in a drawing: their styles.
fn styles_of(drawing: &crate::Drawing, value: &str) -> Vec<crate::WireStyle> {
    wire_of(drawing, value)
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Wire { style, .. } => Some(*style),
            _ => None,
        })
        .collect()
}

/// Notation 4.1 (Q1 and Q2 of the sheets of step 4a): a queue is a pipe of 5 with a core and beads, a notifier dashed
/// and 1.5 wide, both in `wire.channel`, in the mode of color by type as well; an array of queues takes the ticks of an
/// array and stays 5 wide.
#[test]
fn a_queue_is_a_pipe_with_beads_and_a_notifier_is_dashed() {
    use crate::shape::Pattern;
    let drawing = drawing_of(CHANNELS);
    let queue = styles_of(&drawing, "q");
    assert!(!queue.is_empty());
    for style in &queue {
        assert_eq!(
            (style.token, style.width, style.pattern, style.core.is_some(), style.core_width()),
            ("wire.channel", 500, Pattern::Beads, true, 300)
        );
    }
    let notifier = styles_of(&drawing, "n");
    assert!(!notifier.is_empty());
    for style in &notifier {
        assert_eq!((style.token, style.width, style.pattern, style.core), ("wire.channel", 150, Pattern::Dashed, None));
        assert_eq!(style.pattern.dashes(), &[400, 200]);
    }
    let queues = Family { base: Base::Queue, dimensions: 1 };
    let style = crate::size::by_type(true, || crate::size::wire_style(queues, "frame.fill.1"));
    assert_eq!((style.token, style.width, style.ticks), ("wire.channel", 500, 1));
}

/// The beads of a queue, worked by hand: on a straight wire of 40 along x, every 8 from 4, none within `wire.radius`
/// (6) of an end: 12, 20, 28 (4 is too near the start, 36 the end). Around a corner at 20, none within 6 of it either:
/// 12 before it, then from 6 past it, as the chevrons of an error start again, every 8 while 6 before the end: 6, 14.
#[test]
fn the_beads_of_a_queue_keep_clear_of_its_ends_and_bends() {
    assert_eq!(crate::beads(&[(0, 0), (4000, 0)]), [(1200, 0), (2000, 0), (2800, 0)]);
    assert_eq!(crate::beads(&[(0, 0), (2000, 0), (2000, 2000)]), [(1200, 0), (2000, 600), (2000, 1400)]);
}

/// A queue terminal is two bars across, `‖`, of a third of its 6 each: 2 wide, 6 high, at −3 and 1; a notifier a hollow
/// circle of radius 3 (notation 4.1).
#[test]
fn the_terminals_of_a_channel() {
    let half = 300;
    let bars = crate::size::terminal(Family { base: Base::Queue, dimensions: 0 }, 0, 0, 100, false);
    let rects: Vec<(i64, i64, i64, i64)> = bars
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect { x, y, width, height, .. } => Some((*x, *y, *width, *height)),
            _ => None,
        })
        .collect();
    assert_eq!(rects, [(-300, -300, 200, 600), (100, -300, 200, 600)]);
    let ring = crate::size::terminal(Family { base: Base::Notifier, dimensions: 0 }, 0, 0, 100, false);
    assert!(
        matches!(ring.as_slice(), [Shape::Circle { radius, paint, .. }] if *radius == half && paint.fill == Some(crate::Colour::Token("node.fill"))),
        "{ring:?}"
    );
}

/// The terminal of a function reference is `ƒ` in the paint of its wire (notation 4.1, #658), worked by hand from the
/// glyph of Hack 3.003 (`uni0192`, its ink from 426 under the baseline to 1556 over it, 0 to 1200 across, an em of 2048,
/// an advance of 1233): its ink as tall as a terminal is across, 6, at a size of 600 × 2048 / 1982 = 619 (rounded down);
/// its middle, (1556 − 426) / 2 = 565 over the baseline, on the centre: the baseline at 565 × 619 / 2048 = 171 under it;
/// its ink centred across: the start 600 × 619 / 2048 = 181 left of it; one cell wide, 1233 × 619 / 2048 = 373. Shown at
/// every zoom, as the other terminals; on a disc of the fill of a node of radius 3, which hides the end of its wire as
/// the hollow circle it replaces did. In the mode of color by type, in `type.function` (4.3). A letter, it is not turned
/// on the top or the bottom side of a block (3.2): the same shapes there as on the left.
#[test]
fn the_terminal_of_a_function_reference_is_f() {
    let function = Family { base: Base::Function, dimensions: 0 };
    let glyph = |token: &'static str, (x, y): (i64, i64)| {
        vec![
            Shape::Circle { x, y, radius: 300, paint: crate::Paint::fill("node.fill") },
            Shape::Text {
                x: x - 181,
                y: y + 171,
                size: 619,
                width: 373,
                runs: vec![crate::shape::Run { token, text: "ƒ".to_owned() }],
                detail: crate::Detail::Title,
                ground: None,
            },
        ]
    };
    assert_eq!(crate::size::terminal(function, 0, 0, 100, false), glyph("wire.data", (0, 0)));
    // Provisional (notation 3.2, #658): an ignored output of a function keeps its `ƒ`, which cannot be hollow.
    assert_eq!(crate::size::terminal(function, 0, 0, 100, true), glyph("wire.data", (0, 0)));
    assert_eq!(crate::size::by_type(true, || crate::size::terminal(function, 0, 0, 100, false)), glyph("type.function", (0, 0)));

    // On the left, then the top and the bottom side of a block: the same shapes, centred on the input.
    let sized = |terminals: &str| {
        let callee = format!("labcraft 1\n\nfn q(f: fn(f64) -> (f64)) -> (n: i64) {{\n    n = 1\n}}\n{terminals}");
        let main = "labcraft 1\n\nuse core\n\nfn main() -> (r: i64) {\n    r = q(core.neg)\n}\n";
        let (checked, names) = checked(&[("main.lcf", main), ("q.lcf", &callee)]);
        assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
        let graph = graph(&checked, &names, "main.lcf");
        let node = graph.nodes.iter().find(|node| matches!(node.kind, Kind::Call { .. })).unwrap();
        Sizer::new(false).size(node, None, None)
    };
    for terminals in ["", "\nterminals {\n    top 2 f\n}\n", "\nterminals {\n    bottom 2 f\n}\n"] {
        let block = sized(terminals);
        let at = block.inputs[0];
        let expected = glyph("wire.data", at);
        assert!(expected.iter().all(|shape| block.shapes.contains(shape)), "{terminals:?} {at:?} {:?}", block.shapes);
    }

    // In the SVG, the `ƒ` of the input of `core.call` follows its disc, in the paint of the wire, 1.81 left of its centre and its baseline 1.71 under it, at a size of 6.19.
    let main = "labcraft 1\n\nuse core\n\nfn main(f: fn(f64) -> (f64), x: f64) -> (y: f64) {\n    y = core.call(f, x)\n}\n";
    let written = svg(&drawing_of(main), crate::Theme::Light);
    let hundredths = |number: &str| -> i64 {
        let (whole, part) = number.split_once('.').unwrap_or((number, ""));
        let part = format!("{part:0<2}");
        whole.parse::<i64>().unwrap() * 100 + (if whole.starts_with('-') { -1 } else { 1 }) * part.parse::<i64>().unwrap()
    };
    let attribute = |line: &str, name: &str| -> i64 {
        let (_, rest) = line.split_once(&format!(" {name}=\"")).unwrap();
        hundredths(rest.split_once('"').unwrap().0)
    };
    let lines: Vec<&str> = written.lines().collect();
    let glyphs: Vec<(&str, &str)> = lines
        .windows(2)
        .filter_map(|pair| match pair {
            [disc, text] if text.ends_with(">ƒ</text>") && disc.starts_with("<circle ") => Some((*disc, *text)),
            _ => None,
        })
        .collect();
    // The square of `f`, on the edge, holds its own (`primitives::the_square_of_a_function_holds_its_sign`).
    assert_eq!(glyphs.len(), 1, "{written}");
    for (disc, text) in glyphs {
        assert!(disc.starts_with("<circle ") && disc.ends_with(" r=\"3\" style=\"fill: var(--node-fill)\"/>"), "{disc}");
        assert!(text.contains(" font-size=\"6.19\" style=\"fill: var(--wire-data)\">"), "{text}");
        assert_eq!((attribute(text, "x"), attribute(text, "y")), (attribute(disc, "cx") - 181, attribute(disc, "cy") + 171), "{disc}\n{text}");
    }
}

/// The type argument of `queue.new` is written on its block, under its icon (spec A.5, notation 3.2): the block keeps its
/// 40, the `plus` of the bottom right of its icon is raised to the top of the rest; its file (`libs/queue/new.lcf`, grid
/// 32) draws the `stack-2` with three paths in the top left, the highest at 4.52, and the `plus` with two in the bottom
/// right, the highest at 16.828: it rises by 12.308 of 32, rounded to 12.31. `notifier.new` without one shows its icon
/// whole. Their blocks are those of their files, in the teal of a channel.
#[test]
fn the_type_of_a_new_queue_is_written_on_its_block() {
    let drawing = drawing_of(CHANNELS);
    let texts = |node: &str| -> Vec<String> {
        let group = drawing.groups.iter().find(|group| group.node == node).unwrap();
        group
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Text { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect::<String>()),
                _ => None,
            })
            .collect()
    };
    assert!(texts("q").iter().any(|text| text == "f64"), "{:?}", texts("q"));
    let icons = |node: &str| {
        drawing.groups.iter().find(|group| group.node == node).unwrap().shapes.iter().filter(|shape| matches!(shape, Shape::Icon { .. })).count()
    };
    assert_eq!((icons("q"), icons("n"), icons("y")), (2, 1, 1));
    let placed: Vec<(i64, i64, i64, i64, usize)> = drawing
        .groups
        .iter()
        .find(|group| group.node == "q")
        .unwrap()
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Icon { x, y, width, height, icon } => Some((*x, *y, *width, *height, *icon)),
            _ => None,
        })
        .collect();
    let [(x, y, width, height, whole), (raised_x, raised_y, raised_width, raised_height, raised)] = placed[..] else { panic!("{placed:?}") };
    assert_eq!((raised_x, raised_y, raised_width, raised_height), (x, y - height * 1231 / 3200, width, height));
    assert_eq!((drawing.icons[whole].items.len(), drawing.icons[raised].items.len()), (3, 2));
    // The block of 40, as that of `notifier.new`, which has no type to write.
    let block_width = |node: &str| {
        let group = drawing.groups.iter().find(|group| group.node == node).unwrap();
        group.shapes.iter().find_map(|shape| match shape {
            Shape::Rect { width, .. } => Some(*width),
            _ => None,
        })
    };
    assert_eq!((block_width("q"), block_width("n")), (Some(4000), Some(4000)));
    let teal = drawing
        .groups
        .iter()
        .find(|group| group.node == "y")
        .unwrap()
        .shapes
        .iter()
        .any(|shape| matches!(shape, Shape::Rect { paint, .. } if paint.fill == Some(crate::Colour::Written(0x0B_6B57, 0x0B_6B57))));
    assert!(teal);
}

/// `notifier.new<T>` splits its icon as `queue.new<T>` does (notation 3.2): its file (`libs/notifier/new.lcf`, grid 32)
/// draws the `bell` with two paths in the top left, the highest point that of the arc of radius 1.12 centred at
/// (9, 5.08), 3.96, and the `plus` with two in the bottom right, the highest at 16.828: it rises by 12.868 of 32, rounded
/// to 12.87. The block keeps its 40, and the type is written on the line of the third place.
#[test]
fn the_type_of_a_new_notifier_is_written_under_its_icon() {
    let drawing = drawing_of(
        "labcraft 1\n\nuse notifier\n\n/// A notifier.\nfn main(x: bool) -> (z: bool) {\n    n = notifier.new<bool>(initial: x)\n    z = notifier.latest(n)\n}\n",
    );
    let group = drawing.groups.iter().find(|group| group.node == "n").unwrap();
    let placed: Vec<(i64, i64, i64, i64, usize)> = group
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Icon { x, y, width, height, icon } => Some((*x, *y, *width, *height, *icon)),
            _ => None,
        })
        .collect();
    let [(x, y, width, height, whole), (raised_x, raised_y, raised_width, raised_height, raised)] = placed[..] else { panic!("{placed:?}") };
    assert_eq!((raised_x, raised_y, raised_width, raised_height), (x, y - height * 1287 / 3200, width, height));
    assert_eq!((drawing.icons[whole].items.len(), drawing.icons[raised].items.len()), (2, 2));
    let texts: Vec<String> = group
        .shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { runs, .. } => Some(runs.iter().map(|run| run.text.as_str()).collect::<String>()),
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|text| text == "bool"), "{texts:?}");
    // Its middle on the line of the third place, 24 down the block; a text is placed by its baseline, half its cap height
    // below its middle.
    let top = group.shapes.iter().find_map(|shape| match shape {
        Shape::Rect { y, .. } => Some(*y),
        _ => None,
    });
    let middle = group.shapes.iter().find_map(|shape| match shape {
        Shape::Text { y, size, runs, .. } if runs.iter().map(|run| run.text.as_str()).collect::<String>() == "bool" => {
            let cap = labcraft_types::text::scale(u64::from(labcraft_types::text::CAP_HEIGHT), *size).unwrap_or(0);
            Some(*y - (cap + 1) / 2)
        }
        _ => None,
    });
    assert_eq!(middle.zip(top).map(|(middle, top)| middle - top), Some(2400));
    let block = group.shapes.iter().find_map(|shape| match shape {
        Shape::Rect { width, .. } => Some(*width),
        _ => None,
    });
    assert_eq!(block, Some(4000));
}

/// The SVG draws the beads in the paint of the wire, and the setting of the channels' colour changes the value of
/// `wire.channel` in the style of the drawing, never the tokens of its shapes (commands.md 9.10).
#[test]
fn the_beads_are_drawn_and_the_channel_colour_is_the_users() {
    let (checked, names) = checked(&[("main.lcf", CHANNELS)]);
    let draw_in = |view: &ViewState| {
        let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, view, &DiagramLimits::default()) else { panic!() };
        drawing
    };
    let plain = draw_in(&ViewState::default());
    let text = svg(&plain, crate::Theme::Light);
    assert!(text.contains("style=\"fill: var(--wire-channel); stroke: none\""), "{text}");
    assert!(text.contains("--wire-channel: #0B6B57;"), "{text}");
    // A dark red that holds 4.5:1 on every light ground, so it is kept as written there.
    let red = labcraft_graph::Rgb::parse("#8B1A1A").unwrap();
    let mine = draw_in(&ViewState { appearance: crate::Appearance { channel_color: Some(red), ..Default::default() }, ..ViewState::default() });
    assert_eq!(crate::style::scope(&mine.style, || crate::style::color("wire.channel", false)), Some(0x8B_1A1A));
    assert_eq!(mine.groups, plain.groups);
}

/// The marks of a wire are not written one by one where it runs far (#1049): with the nodes that read the queue and the errors
/// ten times further, an SVG has some digits more. The beads and the chevrons there are two patterns, each once.
#[test]
fn an_svg_does_not_grow_with_the_length_of_its_wires() {
    let far = |x: i64| svg(&drawing_with_layout(CHANNELS, &format!("node e2 at ({x}, 200)")), crate::Theme::Light);
    let (near, far) = (far(2_000), far(20_000));
    assert!(far.len() < near.len() + 1_000, "{} bytes, and {} ten times further", near.len(), far.len());
    let ids = |start: &str, end: char| -> std::collections::BTreeSet<String> {
        far.split(start).skip(1).filter_map(|rest| rest.split(end).next()).map(str::to_owned).collect()
    };
    let defined = ids("<pattern id=\"", '"');
    assert_eq!((defined.len(), far.matches("<pattern ").count()), (2, 2), "{defined:?}");
    assert_eq!(ids("url(#", ')'), defined);
}

const HOLES: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    _ = match ? {\n        _ => {}\n    }\n    _ = handle ? {\n        ok => {}\n        _ => {}\n    }\n    _ = for item in ? {}\n    _ = loop {\n        until ?\n    }\n    k = \"?\"\n    y = core.add(x, ?)\n}\n";

/// Notation 2.5 and 2.7: a hole is a pill `?` dashed in `mark.invalid`, wherever nothing feeds a place yet: an input, what a
/// `match` or a `handle` looks at, what a `for` goes over, an `until`. The text `"?"` is a constant like another.
#[test]
fn a_hole_is_a_dashed_pill() {
    let drawing = drawing_that_says(&[("main.lcf", HOLES)], &["LC2101"]);
    let shapes: Vec<&Shape> = drawing.loose.iter().chain(drawing.groups.iter().flat_map(|group| &group.shapes)).collect();
    let dashed = shapes
        .iter()
        .filter(|shape| matches!(shape, Shape::Rect { paint, .. } if paint.dashed && paint.stroke_token() == Some("mark.invalid")))
        .count();
    let marks = shapes.iter().filter(|shape| matches!(shape, Shape::Text { runs, .. } if runs.iter().any(|run| run.token == "mark.invalid"))).count();
    assert_eq!((dashed, marks), (5, 5));
    let text = |wanted: &str| {
        shapes.iter().find_map(|shape| match shape {
            // Not the `?` of `x`, an input without a default, in grey.
            Shape::Text { runs, .. } => runs.iter().find(|run| run.text == wanted && run.token != "ink.muted").map(|run| run.token),
            _ => None,
        })
    };
    assert_eq!(text("?"), Some("mark.invalid"));
    // The line of each, from its box to its terminal.
    let lines =
        shapes.iter().filter(|shape| matches!(shape, Shape::Poly { closed: false, paint, .. } if paint.stroke_token() == Some("mark.invalid")));
    assert_eq!(lines.count(), 5);
}

/// Notation 2.5: a required input that the call leaves out is drawn as the hole that the text writes, `?`, since it is the
/// same state for the one who draws; a field of a template that nothing gives too. An input with a default keeps its dot.
#[test]
fn a_required_input_left_out_is_drawn_as_a_hole() {
    use crate::Holds;
    let g = "labcraft 1\n\nuse core\n\nfn g(a: f64, b: f64 = 2.0) -> (y: f64) {\n    y = core.add(a, b)\n}\n";
    let main = "labcraft 1\n\nuse core\nuse string\n\nfn main(x: f64) -> (y: f64) {\n    s = core.add()\n    p = core.mul(x, ?)\n    q = g()\n    t = string.format(\"{v}\")\n    y = x\n}\n";
    let (checked, names) = checked(&[("g.lcf", g), ("main.lcf", main)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    let port = |name: &str| drawing.ports.iter().find(|port| port.input && port.name == name).unwrap_or_else(|| panic!("no input {name}"));
    for (name, holds) in [("s.a", Holds::Missing), ("s.b", Holds::Missing), ("p.b", Holds::Hole), ("q.a", Holds::Missing), ("t.v", Holds::Missing)] {
        assert_eq!(port(name).holds, holds, "{name}");
        assert!(port(name).constant.is_some(), "{name} has its box");
    }
    assert_eq!((&port("q.b").holds, port("q.b").constant), (&Holds::Default("2.0".to_owned()), None));
    let shapes = drawing.loose.iter().chain(drawing.groups.iter().flat_map(|group| &group.shapes));
    let dashed = shapes.filter(|shape| matches!(shape, Shape::Rect { paint, .. } if paint.dashed && paint.stroke_token() == Some("mark.invalid")));
    assert_eq!(dashed.count(), 5);
}

/// Scenario 6 of acceptance-0.8.0.md: a structure that gives nothing has no terminal on its right edge, and no `_`; one
/// whose value is dropped (`_ = match … { … yield v }`) keeps its hollow one.
#[test]
fn a_structure_that_gives_nothing_has_no_terminal_on_its_right() {
    let drawing = drawing_that_says(&[("main.lcf", HOLES)], &["LC2101"]);
    let right = |drawing: &crate::Drawing| drawing.ports.iter().filter(|port| port.caption == "_").count();
    assert_eq!(right(&drawing), 0);
    let written = |drawing: &crate::Drawing| {
        let groups = drawing.groups.iter().flat_map(|group| &group.shapes);
        groups.filter(|shape| matches!(shape, Shape::Text { runs, .. } if runs.iter().any(|run| run.text == "_"))).count()
    };
    assert_eq!(written(&drawing), 0);
    let dropped = drawing_of(
        "labcraft 1\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    _ = match on {\n        true => yield x\n        false => yield 0.0\n    }\n    y = x\n}\n",
    );
    // Its output, and the `yield` of each of its two arms.
    assert_eq!((right(&dropped), written(&dropped)), (3, 2));
}

/// A call without `after:` has the order terminal where one would stand, latent, after every other port: it takes an
/// order wire from any value, as `wire.connect` to `node.after` writes it (notation 2.7, #349). A call that has one keeps
/// it, and has no latent one; a structure has none. Written by hand from notation 2.7 and 3.1.
#[test]
fn a_call_without_after_has_a_latent_order_terminal_that_takes_any_value() {
    let text =
        "labcraft 1\n\nuse core\n\nfn main(x: f64, flag: bool) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0, after: flag)\n}\n";
    let (checked, names) = checked(&[("main.lcf", text)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!()
    };
    let orders: Vec<(&str, bool)> = drawing.ports.iter().filter(|port| port.order).map(|port| (port.name.as_str(), port.latent)).collect();
    assert_eq!(orders, [("y.after", false), ("a.after", true)]);
    let first_latent = drawing.real_ports().len();
    assert!(drawing.ports[first_latent..].iter().all(|port| port.latent), "the latent ones come last");
    let a = drawing.placed.iter().position(|placed| placed.name == "a").unwrap();
    assert_eq!(drawing.latent_order_of(a), Some(first_latent));
    let flag = drawing.ports.iter().position(|port| port.name == "flag" && !port.input).unwrap();
    let verdicts = crate::wiring(&drawing, flag);
    assert!(matches!(verdicts[first_latent], Some(crate::Verdict::Takes { replaces: false, .. })), "{:?}", verdicts[first_latent]);
}

/// The tab of an arm `_` (notation 5.2, #828): `other`, a name `other` or numbered by N-14 alone, another name after it.
#[test]
fn the_tab_of_the_arm_other_says_other_once() {
    let tabs: Vec<Option<String>> = ["_", "_(other)", "_(other2)", "_(err)", "_(other1)", "_(other02)", "other2", "ok"].map(crate::other_of).into();
    let expected = [Some("other"), Some("other"), Some("other2"), Some("other (err)"), Some("other (other1)"), Some("other (other02)"), None, None];
    assert_eq!(tabs, expected.map(|tab| tab.map(str::to_owned)));
}

/// The kind of the element that "Add to the front panel" adds for each terminal of the frame (notation 2.6), by hand from the
/// table of spec 10: a number is a `numeric`, a text a `text_box`; a `bool` read is a `switch`, one written a `led`; an
/// enumeration without values a `dropdown`, a `led` once written, as one with values; arrays, waveforms and structs of arrays
/// have indicators only, and an `error` too; an opaque type, an array of texts and an element parameter have none.
#[test]
fn a_terminal_of_the_frame_knows_the_element_it_can_have_on_the_panel() {
    let text = "labcraft 1\n\nfn main(x: f64[V], t: string, b: bool, m: Mode, s: Shape, a: [f64], c: Curve, e: error, l: [string], stop: element bool) -> (\n    x2: f64[V],\n    t2: string,\n    b2: bool,\n    m2: Mode,\n    s2: Shape,\n    a2: [f64],\n    g2: [f64; 2],\n    c2: Curve,\n    w2: waveform<f64[V]>,\n    e2: error,\n    l2: [string],\n) {\n    x2 = x\n}\n";
    let mode = "labcraft 1\n\ntype Mode = enum {\n    Fast,\n    Slow,\n}\n";
    let shape = "labcraft 1\n\ntype Shape = enum {\n    Dot,\n    Disc(f64),\n}\n";
    let curve = "labcraft 1\n\ntype Curve = struct {\n    x: [f64],\n    y: [f64],\n}\n";
    let (checked, names) = checked(&[("main.lcf", text), ("Mode.lct", mode), ("Shape.lct", shape), ("Curve.lct", curve)]);
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!("not drawn")
    };
    let kinds: Vec<(&str, &str)> =
        drawing.ports.iter().filter(|port| port.frame && port.placed.is_none()).map(|port| (port.caption.as_str(), port.on_panel.as_str())).collect();
    let of = |name: &str| kinds.iter().find(|(found, _)| *found == name).unwrap_or_else(|| panic!("no terminal {name}: {kinds:?}")).1;
    let inputs = ["x", "t", "b", "m", "s", "a", "c", "e", "l", "stop"].map(of);
    assert_eq!(inputs, ["numeric", "text_box", "switch", "dropdown", "", "", "", "", "", ""]);
    let outputs = ["x2", "t2", "b2", "m2", "s2", "a2", "g2", "c2", "w2", "e2", "l2"].map(of);
    assert_eq!(outputs, ["numeric", "text_box", "led", "led", "led", "chart", "chart", "graph", "chart", "error", ""]);
}

/// What the title of the submenu of a node says, and what "Go to definition" opens (notation 2.6): a function of the project
/// of a library of `dependencies` or of one shipped with LabCraft, by the name that the window lists; not a primitive, nor a function of a
/// folder of `--lib-path`.
#[test]
fn a_call_knows_what_it_calls_and_what_it_opens() {
    struct Beside;
    impl Libraries for Beside {
        fn find(&self, name: &str, _: Origin) -> Found {
            let origin = match name {
                "visa" => Origin::Shipped,
                "bench" => Origin::Project,
                _ => return Found::NotFound,
            };
            let mut library = LibrarySource::new(name.to_owned(), format!("<{name}>"), origin);
            library.files.push(source("own.lcf", OWN));
            Found::Library(Box::new(library))
        }
        fn linked(&self, place: &std::path::Path, path: &str) -> labcraft_check::Linked {
            labcraft_check::Linked::Folder { place: place.join(path), leads_to: path.to_owned() }
        }
        fn under(&self, place: &std::path::Path, _: &[&str], shown: &str) -> Found {
            let mut library = LibrarySource::new("meas".to_owned(), shown.to_owned(), Origin::Project);
            library.place = place.to_path_buf();
            library.files.push(source(&format!("{shown}/own.lcf"), OWN));
            Found::Library(Box::new(library))
        }
    }
    const OWN: &str = "labcraft 1\n\nfn own(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let main = "labcraft 1\n\nuse bench\nuse core\nuse meas\nuse visa\n\nfn main(x: f64) -> (y: f64) {\n    a = visa.own(x)\n    b = bench.own(a)\n    c = core.add(b, 1.0)\n    d = meas.own(c)\n    y = half(d)\n}\n";
    let half = "labcraft 1\n\nfn half(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let mut names = Interner::new();
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    root.files.extend([source("main.lcf", main), source("half.lcf", half)]);
    root.manifest = Some(Ok("[dependencies]\nmeas = { path = \"../meas\" }\n".to_owned()));
    let checked = check(root, &Beside, &mut names, &Limits::default());
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &ViewState::default(), &DiagramLimits::default()) else {
        panic!("not drawn")
    };
    let calls: Vec<(&str, &str)> = drawing.placed.iter().map(|placed| (placed.what.as_str(), placed.opens.as_str())).collect();
    for expected in [("visa.own", "visa.own"), ("meas.own", "meas.own"), ("bench.own", ""), ("core.add", ""), ("half", "half")] {
        assert!(calls.contains(&expected), "{expected:?} in {calls:?}");
    }
}

/// Notation 2.1, "A partial `layout` section": a free node of the chain that slides out from under a placed node stops before
/// the next node of the chain that the file places, "so that the chain never runs backward". Here `out` covers the right end
/// of `e2`; `e3`, free too, stands between `e2` and `e4`, which the file places where the automatic placement puts it.
#[test]
fn a_free_node_of_the_chain_that_slides_leaves_room_for_the_next_one_before_a_placed_one() {
    let main = "labcraft 1\n\nuse core\nuse time\n\nfn main(a: f64, err: error = none) -> (out: f64, err: error) {\n    \
                e1 = time.wait(1 ms, err: err)\n    e2 = time.wait(2 ms, err: e1)\n    e3 = time.wait(3 ms, err: e2)\n    \
                e4 = time.wait(4 ms, err: e3)\n    out = core.neg(a)\n    err = e4\n}\n";
    let automatic = drawing_with_layout(main, "");
    let stands =
        |drawing: &crate::Drawing, name: &str| drawing.in_frame(drawing.placed.iter().position(|placed| placed.name == name).unwrap()).unwrap();
    let (width, (second, top), fourth) = (placed_named(&automatic, "e2").width, stands(&automatic, "e2"), stands(&automatic, "e4").0);
    let layout = format!("node e4 at ({}, {})\n    node out at ({}, {})", fourth / 100, top / 100, (second + width) / 100 - 8, top / 100 + 8);
    let drawing = drawing_with_layout(main, &layout);
    let (e2, e3, e4) = (stands(&drawing, "e2").0, stands(&drawing, "e3").0, stands(&drawing, "e4").0);
    assert_eq!(e2, second, "{layout}\n`e2` moved to {e2}; without entries it is at {second}; `e3` at {e3}, `e4` at {e4}; {:?}", drawing.warnings);
    assert!(
        e3 + width + crate::style::min_channel() <= e4,
        "{layout}\nwidth {width}; `e3` from {e3} to {}, then the narrowest channel to `e4` at {e4}; `e2` at {e2}; without entries `e2` at {second}, `e3` at {}; {:?}",
        e3 + width,
        stands(&automatic, "e3").0,
        drawing.warnings
    );
}

/// The same chain with five free nodes between `e2` and the placed `e8`. A sum of widths leaves out the channels, so the
/// last free node used to run past `e8`; the last free node itself must stop the narrowest channel before it.
#[test]
fn a_long_free_chain_still_stops_before_the_placed_node() {
    let main = "labcraft 1\n\nuse core\nuse time\n\nfn main(a: f64, err: error = none) -> (out: f64, err: error) {\n    \
                e1 = time.wait(1 ms, err: err)\n    e2 = time.wait(2 ms, err: e1)\n    e3 = time.wait(3 ms, err: e2)\n    \
                e4 = time.wait(4 ms, err: e3)\n    e5 = time.wait(5 ms, err: e4)\n    e6 = time.wait(6 ms, err: e5)\n    \
                e7 = time.wait(7 ms, err: e6)\n    e8 = time.wait(8 ms, err: e7)\n    out = core.neg(a)\n    err = e8\n}\n";
    let automatic = drawing_with_layout(main, "");
    let stands =
        |drawing: &crate::Drawing, name: &str| drawing.in_frame(drawing.placed.iter().position(|placed| placed.name == name).unwrap()).unwrap();
    let (width, (second, top), last_width, placed) =
        (placed_named(&automatic, "e2").width, stands(&automatic, "e2"), placed_named(&automatic, "e7").width, stands(&automatic, "e8").0);
    let layout = format!("node e8 at ({}, {})\n    node out at ({}, {})", placed / 100, top / 100, (second + width) / 100 - 8, top / 100 + 8);
    let drawing = drawing_with_layout(main, &layout);
    let e2 = stands(&drawing, "e2").0;
    let last = stands(&drawing, "e7").0;
    assert_eq!(
        e2, second,
        "{layout}\n`e2` moved to {e2}; without entries it is at {second}; `e7` at {last}, `e8` at {placed}; {:?}",
        drawing.warnings
    );
    assert!(
        last + last_width + crate::style::min_channel() <= placed,
        "{layout}\n`e7` from {last} to {}, then the narrowest channel to `e8` at {placed}; `e2` at {e2}; {:?}",
        last + last_width,
        drawing.warnings
    );
}
