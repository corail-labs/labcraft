//! The shapes of the constants (visual notation 2.7, "Constants"). Each expected number is worked out by hand from its
//! table and from 2.3: a cell is 1233/2048 of the size, so at 10, 1 cell is 6.02, 4 are 24.08, 7 are 42.14, 12 are 72.25
//! and 14 are 84.29; a text keeps 4 from the edge of its box, and 6 from the round end of a number, half its height.

use super::{checked, drawing_seen, drawing_that_says, index_of, wire_into};
use crate::constant::{Constant, ConstantBox, Content, Enlarged, Form, MOST_LINES, NODE_HEIGHT, given, lines_in};
use crate::graph::{Base, Family};
use crate::shape::Paint;
use crate::size::by_type;
use crate::{DiagramLimits, Drawing, Drawn, Holds, Opening, Shape, ViewState, draw};

fn family(base: Base) -> Family {
    Family { base, dimensions: 0 }
}

fn constant(text: &str, form: Form) -> Constant {
    Constant { text: text.to_owned(), form }
}

fn number(value: &str, unit: &str) -> Constant {
    constant(&format!("{value} {unit}"), Form::Number { value: value.to_owned(), unit: Some(unit.to_owned()) })
}

fn text(inner: &str) -> Constant {
    constant(&format!("\"{inner}\""), Form::Text(inner.to_owned()))
}

/// The texts of shapes, each with the token of its runs.
pub(super) fn written(shapes: &[Shape]) -> Vec<Vec<(String, &'static str)>> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Text { runs, .. } => Some(runs.iter().map(|run| (run.text.clone(), run.token)).collect()),
            _ => None,
        })
        .collect()
}

/// The text of a constant in its box, all its runs joined.
fn shown(constant: &Constant, base: Base) -> String {
    written(&ConstantBox::of(constant, family(base)).shapes(0, 0)).concat().into_iter().map(|(text, _)| text).collect()
}

#[test]
fn a_boolean_is_a_toggle_without_text() {
    by_type(true, || {
        let of = |on| ConstantBox::of(&constant("true", Form::Toggle(on)), family(Base::Bool));
        assert_eq!((of(true).width, of(true).height), (2400, 1200));
        let (token, edge) = ("type.boolean", 100);
        // True: filled, its knob of the ground on the right; false: empty, its knob of the colour on the left.
        assert_eq!(
            of(true).shapes(1000, 600),
            [
                Shape::Rect { x: 1000, y: 0, width: 2400, height: 1200, radius: 600, paint: Paint::both(token, token, edge) },
                Shape::Circle { x: 2800, y: 600, radius: 360, paint: Paint::fill("pill.fill") },
            ]
        );
        assert_eq!(
            of(false).shapes(1000, 600),
            [
                Shape::Rect { x: 1000, y: 0, width: 2400, height: 1200, radius: 600, paint: Paint::both("pill.fill", token, edge) },
                Shape::Circle { x: 1600, y: 600, radius: 360, paint: Paint::fill(token) },
            ]
        );
    });
}

#[test]
fn a_number_is_round_on_its_left_and_its_unit_has_its_colour() {
    by_type(true, || {
        let boxed = ConstantBox::of(&number("240.0", "V"), family(Base::Number));
        // 6, 7 cells, 4.
        assert_eq!((boxed.width, boxed.height), (600 + 4214 + 400, 1200));
        let shapes = boxed.shapes(0, 600);
        let [Shape::Poly { points, closed: true, paint }, Shape::Text { x: 600, .. }] = shapes.as_slice() else { panic!("{shapes:?}") };
        assert_eq!(*paint, Paint::both("pill.fill", "type.number", 100));
        // Square on the right, a half circle of 6 on the left: its ends on the top and the bottom, its middle on the edge.
        assert!([(5214, 0), (5214, 1200), (600, 0), (600, 1200), (0, 600)].iter().all(|corner| points.contains(corner)), "{points:?}");
        let off = |&(x, y): &(i64, i64)| (((x - 600).pow(2) + (y - 600).pow(2)) as f64).sqrt() - 600.0;
        assert!(points.iter().filter(|(x, _)| *x < 600).all(|point| off(point).abs() < 2.0), "{points:?}");
        assert_eq!(written(&shapes), [[("240.0 ".to_owned(), "pill.text"), ("V".to_owned(), "type.number")]]);
        // A duration is a number; one without a unit has one ink; a long one is cut at 8 cells, its unit with it.
        assert_eq!(written(&ConstantBox::of(&number("200", "ms"), family(Base::Number)).shapes(0, 0))[0][1], ("ms".to_owned(), "type.number"));
        let plain = constant("0.5", Form::Number { value: "0.5".to_owned(), unit: None });
        assert_eq!(written(&ConstantBox::of(&plain, family(Base::Number)).shapes(0, 0)), [[("0.5".to_owned(), "pill.text")]]);
        assert_eq!(shown(&number("1234567.125", "V"), Base::Number), "1234567\u{2026}");
        assert_eq!(shown(&number("-55.0", "degC"), Base::Number), "-55.0 d\u{2026}");
    });
}

/// A number is whole where there is room for it, in standard view and on a named constant; a text and a list stay cut.
#[test]
fn a_number_is_whole_in_standard_view_and_on_a_named_constant() {
    let whole = |constant: &Constant, base: Base| -> String {
        written(&ConstantBox::whole(constant, family(base)).shapes(0, 0)).concat().into_iter().map(|(text, _)| text).collect()
    };
    let code = constant("-1073807339", Form::Number { value: "-1073807339".to_owned(), unit: None });
    assert_eq!((shown(&code, Base::Number), whole(&code, Base::Number)), ("-107380\u{2026}".to_owned(), "-1073807339".to_owned()));
    assert_eq!(whole(&number("-55.0", "degC"), Base::Number), "-55.0 degC");
    assert_eq!(whole(&text("MEAS:VOLT:DC? 10"), Base::Text), shown(&text("MEAS:VOLT:DC? 10"), Base::Text));
    let main = "labcraft 1\n\nuse core\n\nfn main(x: i32) -> (y: i32, z: i32) {\n    code = -1073807339\n    y = core.add(x, code)\n    \
                z = core.add(x, -1073807339)\n}\n";
    let texts = |standard_everywhere: bool| -> Vec<String> {
        let drawing = drawing_of(main, &ViewState { standard_everywhere, ..ViewState::default() });
        drawing.groups.iter().filter(|group| group.is_node()).flat_map(|group| written(&group.shapes).concat()).map(|(text, _)| text).collect()
    };
    let count = |texts: &[String], text: &str| texts.iter().filter(|written| written.as_str() == text).count();
    // In compact view the inline constant is cut and the named one is whole; in standard view both are whole.
    let (compact, standard) = (texts(false), texts(true));
    assert_eq!((count(&compact, "-1073807339"), count(&compact, "-107380\u{2026}")), (1, 1), "{compact:?}");
    assert_eq!(count(&standard, "-1073807339"), 2, "{standard:?}");
}

#[test]
fn a_text_has_a_bar_on_its_left_and_is_cut_at_12_cells() {
    by_type(true, || {
        let boxed = ConstantBox::of(&text("MEAS:VOLT:DC?"), family(Base::Text));
        // The bar 3.5, 4, 12 cells, 4: 13 cells are cut to 11 and `…`.
        assert_eq!((boxed.width, boxed.height), (350 + 400 + 7225 + 400, 1200));
        let shapes = boxed.shapes(0, 600);
        assert_eq!(shapes[0], Shape::Rect { x: 0, y: 0, width: 8375, height: 1200, radius: 0, paint: Paint::both("pill.fill", "type.text", 100) });
        assert_eq!(shapes[1], Shape::Rect { x: 0, y: 0, width: 350, height: 1200, radius: 0, paint: Paint::fill("type.text") });
        assert!(matches!(shapes[2], Shape::Text { x: 750, .. }));
        assert_eq!(shown(&text("MEAS:VOLT:DC?"), Base::Text), "MEAS:VOLT:D\u{2026}");
        assert_eq!(shown(&text("MEAS:VOLT:DC"), Base::Text), "MEAS:VOLT:DC");
        assert_eq!(shown(&text("\n"), Base::Text), "\u{21B5}");
        // An empty text keeps the place of a character.
        assert_eq!(ConstantBox::of(&text(""), family(Base::Text)).width, 350 + 400 + 602 + 400);
    });
}

#[test]
fn what_one_picks_in_a_list_has_an_arrow_on_its_right() {
    by_type(true, || {
        let list = |text: &str| constant(text, Form::List);
        for (value, base, token) in
            [("Pass", Base::Enum, "type.enum"), ("none", Base::Error, "wire.error"), ("core", Base::Function, "type.function")]
        {
            let boxed = ConstantBox::of(&list(value), family(base));
            // 4, 4 cells, 4, the arrow 6, 4.
            assert_eq!((boxed.width, boxed.height), (400 + 2408 + 400 + 600 + 400, 1200), "{value}");
            let shapes = boxed.shapes(0, 600);
            assert_eq!(
                shapes[0],
                Shape::Rect { x: 0, y: 0, width: 4208, height: 1200, radius: 200, paint: Paint::both("pill.fill", token, 100) },
                "{value}"
            );
            // Its tip down, on the middle of its height.
            let arrow = vec![(3208, 400), (3808, 400), (3508, 800)];
            assert_eq!(shapes[2], Shape::Poly { points: arrow, closed: true, paint: Paint::fill(token) }, "{value}");
        }
        assert_eq!(shown(&list("io.timeout"), Base::Error), "io.time\u{2026}");
    });
}

#[test]
fn an_array_is_between_brackets_with_its_count() {
    let array =
        |values: &[&str], count| constant("[…]", Form::Array { first: values.iter().take(4).map(|value| (*value).to_owned()).collect(), count });
    by_type(true, || {
        let boxed = ConstantBox::of(&array(&["0.1", "0.2", "0.5", "1.0"], 12), Family { base: Base::Number, dimensions: 1 });
        // 8, 14 cells, 8: the arm of a bracket and 4 on each side.
        assert_eq!((boxed.width, boxed.height), (800 + 8429 + 800, 1200));
        let shapes = boxed.shapes(0, 600);
        // In the colour of its element, the ground without an outline, a thin line above and below, two brackets.
        assert_eq!(shapes[0], Shape::Rect { x: 0, y: 0, width: 10029, height: 1200, radius: 0, paint: Paint::fill("pill.fill") });
        let line = |points: &[(i64, i64)], width| Shape::Poly { points: points.to_vec(), closed: false, paint: Paint::stroke("type.number", width) };
        assert_eq!(shapes[1], line(&[(400, 0), (9629, 0)], 50));
        assert_eq!(shapes[2], line(&[(400, 1200), (9629, 1200)], 50));
        assert_eq!(shapes[3], line(&[(400, 0), (0, 0), (0, 1200), (400, 1200)], 160));
        assert_eq!(shapes[4], line(&[(9629, 0), (10029, 0), (10029, 1200), (9629, 1200)], 160));
    });
    let shown = |values: &[&str], count| shown(&array(values, count), Base::Number);
    // The example of 2.7: `0.1, 0.2` is 8 cells. Every element shown says how many there are.
    assert_eq!(shown(&["0.1", "0.2", "0.5", "1.0"], 12), "0.1, 0.2, \u{2026} 12");
    assert_eq!(shown(&["1", "2", "3"], 3), "1, 2, 3");
    assert_eq!(shown(&["1", "2", "3", "4"], 4), "1, 2, 3, \u{2026} 4");
    assert_eq!(shown(&[], 0), "");
    // An element that does not hold alone is cut, its own sign before the count.
    assert_eq!(shown(&["\"MEAS:VOLT\"", "\"B\""], 2), "\"MEAS:V\u{2026} 2");
    assert_eq!(shown(&["\"MEAS:VOLT\""], 1), "\"MEAS:V\u{2026}");
}

#[test]
fn a_hole_is_dashed_in_the_ink_of_what_is_wrong() {
    let boxed = ConstantBox::of(&Constant::hole(), family(Base::Number));
    assert_eq!((boxed.width, boxed.height), (600 + 602 + 600, 1200));
    let shapes = boxed.shapes(0, 600);
    let dashed = Paint::both("pill.fill", "mark.invalid", 100).dashed();
    assert_eq!(shapes[0], Shape::Rect { x: 0, y: 0, width: 1802, height: 1200, radius: 600, paint: dashed });
    assert_eq!(written(&shapes), [[("?".to_owned(), "mark.invalid")]]);
    assert!(matches!(boxed.lead((1802, 600), (2602, 600)), Shape::Poly { paint, .. } if paint.stroke_token() == Some("mark.invalid")));
}

/// Without the mode of colour by type, as with `--one-ink`: the same shapes, in the neutral ink; an error keeps its own (4.3).
#[test]
fn without_the_mode_the_shapes_stay_and_the_ink_is_neutral() {
    let inks = |shapes: &[Shape]| -> Vec<&'static str> {
        let paint_of = |shape: &Shape| match shape {
            Shape::Rect { paint, .. } | Shape::Circle { paint, .. } | Shape::Poly { paint, .. } => paint.stroke_token().or(paint.fill_token()),
            _ => None,
        };
        shapes.iter().filter_map(paint_of).collect()
    };
    let cases = [
        (constant("true", Form::Toggle(false)), Base::Bool, "wire.data"),
        (number("240.0", "V"), Base::Number, "wire.data"),
        (text("*IDN?"), Base::Text, "wire.data"),
        (constant("Pass", Form::List), Base::Enum, "wire.data"),
        (constant("none", Form::List), Base::Error, "wire.error"),
    ];
    for (constant, base, token) in cases {
        let (off, on) = (ConstantBox::of(&constant, family(base)), by_type(true, || ConstantBox::of(&constant, family(base))));
        assert!(inks(&off.shapes(0, 0)).iter().all(|ink| *ink == token), "{constant:?}");
        assert_eq!((off.width, off.height, off.shapes(0, 0).len()), (on.width, on.height, on.shapes(0, 0).len()));
    }
}

/// N-14: `duration`, `duration2`, and `e2_2` for a name that ends in a digit.
#[test]
fn a_name_that_the_editor_gives_is_that_of_its_input_numbered_or_not() {
    for (name, base) in [
        ("duration", "duration"),
        ("duration2", "duration"),
        ("duration12", "duration"),
        ("e2_2", "e2"),
        ("e2_3", "e2_2"),
        ("e2_2", "e2_2"),
        ("constant3", "constant"),
    ] {
        assert!(given(name, base), "{name} {base}");
    }
    for (name, base) in [
        ("limit", "b"),
        ("duration1", "duration"),
        ("duration02", "duration"),
        ("durations", "duration"),
        ("e22", "e2"),
        ("duration_2", "duration"),
        ("e2_2", "e2_3"),
        ("e2_1", "e2_2"),
        ("x", ""),
    ] {
        assert!(!given(name, base), "{name} {base}");
    }
}

/// The lines of an enlarged constant: 8, then every 16, 8 at least under the last: 16 holds one, 32 two, 88 five.
#[test]
fn an_enlarged_text_reads_whole() {
    assert_eq!([0, 1600, 3100, 3200, 8800].map(lines_in), [1, 1, 1, 2, 5]);
    // However high the box, a ceiling.
    assert_eq!([100_000_000, i64::MAX].map(lines_in), [MOST_LINES, MOST_LINES]);
    let runs = |inner: &str, size: (i64, i64)| -> Vec<Vec<(String, &'static str)>> {
        let enlarged = Enlarged { size, content: Content::Text(inner.to_owned()) };
        let shapes = ConstantBox::enlarged(&enlarged, family(Base::Text), false).shapes(0, 1200);
        written(&shapes)
    };
    let lines = |inner: &str, size: (i64, i64)| -> Vec<String> {
        runs(inner, size).into_iter().map(|runs| runs.into_iter().map(|(text, _)| text).collect()).collect()
    };
    // 200 wide: 200 less 11.5, 188.5, is 31 cells of 6.02.
    assert_eq!(lines("MEAS:VOLT:DC?\nCONF:VOLT:DC 10, 0.001\n", (20_000, 8800)), ["MEAS:VOLT:DC?\u{21B5}", "CONF:VOLT:DC 10, 0.001\u{21B5}"]);
    // 48 wide: 36.5 is 6 cells. A line goes on under itself, without the sign of a break.
    assert_eq!(lines("ABCDEFGH\nIJ", (4800, 8800)), ["ABCDEF", "GH\u{21B5}", "IJ"]);
    // Three lines in a box of two: `…` takes the place of `↵` on the last line, in the muted ink (#1373).
    assert_eq!(
        runs("A\nB\nC", (4800, 4000)),
        [
            vec![("A".to_owned(), "pill.text"), ("\u{21B5}".to_owned(), "ink.muted")],
            vec![("B".to_owned(), "pill.text"), ("\u{2026}".to_owned(), "ink.muted")],
        ]
    );
    assert_eq!(lines("A\nB", (4800, 4000)), ["A\u{21B5}", "B"]);
    // The three boxes of #1373: 160x16 (24 cells, 1 line), 96x32 (14 cells, 2 lines), and 320x16 (holds whole).
    let path = r"C:\data\measures\notes of the day.txt";
    assert_eq!(runs(path, (16_000, 1600)), [vec![(r"C:\data\measures\notes ".to_owned(), "pill.text"), ("\u{2026}".to_owned(), "ink.muted")]]);
    assert_eq!(
        runs(path, (9600, 3200)),
        [vec![(r"C:\data\measur".to_owned(), "pill.text")], vec![(r"es\notes of t".to_owned(), "pill.text"), ("\u{2026}".to_owned(), "ink.muted")],]
    );
    assert_eq!(lines(path, (32_000, 1600)), [path]);
    // A box with room for one cell alone (16 wide: 4.5 -> 1 cell) shows `…` when more follows.
    assert_eq!(runs("AB", (1600, 1600)), [vec![("\u{2026}".to_owned(), "ink.muted")]]);
    assert_eq!(runs("\u{4E2D}", (1600, 1600)), [vec![("\u{2026}".to_owned(), "ink.muted")]]);
    // A 2-cell wide character at the end of a full line drops so `…` stays within the 6-cell box.
    assert_eq!(lines("ABCD\u{4E2D}E", (4800, 1600)), ["ABCD\u{2026}"]);
    assert_eq!(lines("ABC\u{4E2D}\u{4E2D}", (4800, 1600)), ["ABC\u{4E2D}\u{2026}"]);
    // A size below the least is drawn at the least.
    let small = ConstantBox::enlarged(&Enlarged { size: (100, 100), content: Content::Text("A".to_owned()) }, family(Base::Text), false);
    assert_eq!((small.width, small.height), (NODE_HEIGHT, NODE_HEIGHT));
}

#[test]
fn an_enlarged_array_has_an_element_a_line() {
    let lines = |count: usize, height: i64| {
        let first = (0..count).map(|index| number(&format!("{index}.5"), "V")).collect();
        let enlarged = Enlarged { size: (8800, height), content: Content::Array { first, count, literals: Vec::new(), element_ty: String::new() } };
        written(&by_type(true, || ConstantBox::enlarged(&enlarged, Family { base: Base::Number, dimensions: 1 }, false)).shapes(0, 1200))
    };
    let run = |text: &str, token| (text.to_owned(), token);
    assert_eq!(
        lines(2, 4000),
        [
            vec![run("0", "ink.muted")],
            vec![run("0.5 ", "pill.text"), run("V", "type.number")],
            vec![run("1", "ink.muted")],
            vec![run("1.5 ", "pill.text"), run("V", "type.number")],
        ]
    );
    assert_eq!(lines(3, 4000)[2..], [vec![run("\u{2026}", "ink.muted")]]);
}

pub(super) fn drawing_of(main: &str, view: &ViewState) -> Drawing {
    let (checked, names) = checked(&[("main.lcf", main)]);
    let errors: Vec<_> = checked.report.diagnostics().iter().filter(|diagnostic| diagnostic.severity() == labcraft_types::Severity::Error).collect();
    assert!(errors.is_empty(), "{errors:?}");
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, view, &DiagramLimits::default()) else { panic!() };
    drawing
}

/// Whether the node `name` shows its name beside its box: the first text of its group.
fn shows_its_name(drawing: &Drawing, name: &str) -> bool {
    let placed = drawing.placed.iter().position(|node| node.name == name).unwrap();
    let group = drawing.groups.iter().find(|group| group.is_node() && group.placed == Some(placed)).unwrap();
    written(&group.shapes).first().is_some_and(|runs| runs[0].0 == name)
}

const NAMES: &str = "labcraft 1

use core
use time

fn main(x: f64, done: bool) -> (y: f64, z: f64, err: error) {
    duration = 200 ms
    duration2 = 100 ms
    limit = 2.5
    constant = 4.0
    pause = 1 s
    e1 = time.wait(duration)
    e2 = time.wait(pause, err: e1)
    y = core.add(x, limit)
    z = core.add(x, constant)
    err = loop carry e = e2 {
        next e = time.wait(duration2, err: e)
        until done
    }
}
";

/// 2.7: a name that nobody chose is not drawn, that of an input that it feeds, in a loop too, or `constant`; any other is.
/// Its wire then says it, as that of any value (4); its tooltip always does.
#[test]
fn the_name_that_nobody_chose_is_hidden() {
    let drawing = drawing_of(NAMES, &ViewState::default());
    let shown = ["duration", "duration2", "constant", "limit", "pause"].map(|name| shows_its_name(&drawing, name));
    assert_eq!(shown, [false, false, false, true, true]);
    let title = |name: &str| drawing.groups.iter().find(|group| group.is_node() && group.node == name).map(|group| group.title.clone());
    assert_eq!(title("duration").as_deref(), Some("duration = 200 ms"));
    // The setting "show constant names" draws them all (commands.md 9.11).
    let all = drawing_of(NAMES, &ViewState { constant_names: true, ..ViewState::default() });
    assert_eq!(["duration", "duration2", "constant", "limit", "pause"].map(|name| shows_its_name(&all, name)), [true; 5]);
}

/// 2.7, "Its name" (#741): a constant pasted beside one whose name nobody chose, `duration3` and `constant10` that feed
/// nothing yet, is no more drawn than the first; `limit2`, pasted beside a name chosen, and `pause2`, beside no constant of
/// that name, are drawn.
#[test]
fn a_pasted_constant_whose_name_nobody_chose_stays_hidden() {
    let pasted = NAMES.replace(
        "    pause = 1 s\n",
        "    pause = 1 s\n    duration3 = 200 ms\n    constant9 = 4.0\n    constant10 = 4.0\n    limit2 = 2.5\n    pause2 = 1 s\n",
    );
    let pasted = pasted.replace("core.add(x, constant)", "core.add(x, constant9)");
    let drawing = drawing_of(&pasted, &ViewState::default());
    let shown = ["duration3", "constant10", "limit2", "pause2"].map(|name| shows_its_name(&drawing, name));
    assert_eq!(shown, [false, false, true, true]);
}

/// Every constant of a drawing has its line, from the edge of its box to its terminal, in both views; a named one too.
#[test]
fn every_constant_is_joined_to_its_terminal() {
    const CONSTANTS: &str = "labcraft 1

use core

fn main(x: f64, on: bool) -> (y: f64, z: f64) {
    k = 2.5
    a = core.select(true, 1.0, 2.0)
    b = core.add(a, k)
    y = core.mul(b, x)
    z = core.select(on, x, 0.0)
}
";
    for standard_everywhere in [false, true] {
        let drawing = drawing_of(CONSTANTS, &ViewState { standard_everywhere, ..ViewState::default() });
        let lines: Vec<((i64, i64), (i64, i64))> = drawing
            .groups
            .iter()
            .filter(|group| group.is_node())
            .flat_map(|group| &group.shapes)
            .filter_map(|shape| match shape {
                Shape::Poly { points, closed: false, paint } if paint.width == 150 => Some((*points.first()?, *points.get(1)?)),
                _ => None,
            })
            .collect();
        let inputs: Vec<_> = drawing.ports.iter().filter(|port| matches!(port.holds, Holds::Constant(_))).collect();
        assert_eq!(inputs.len(), 4);
        for port in inputs {
            let (x, y, width, height) = port.constant.unwrap();
            assert_eq!((height, y + height / 2), (1200, port.y), "{}", port.name);
            // In standard view the name stands between the terminal and the box.
            let line = if standard_everywhere { (None, (x, port.y)) } else { (Some((x + width, port.y)), (port.x - 300, port.y)) };
            assert!(lines.iter().any(|&(from, to)| line.0.is_none_or(|start| start == from) && to == line.1), "{}: {lines:?}", port.name);
        }
        let k = drawing.placed.iter().find(|node| node.name == "k").unwrap();
        let (x, y, width, height) = k.constant.unwrap();
        assert_eq!((height, y + height / 2, x + width + 800), (1200, k.y + 800, k.x + k.width));
        assert!(lines.contains(&((x + width, k.y + 800), (k.x + k.width - 300, k.y + 800))));
    }
}

/// The category of an error has no terminal: a list, whole, left of the block on the first place that no terminal takes
/// in compact view, its line to the edge; after the name in standard view (notation 2.7).
#[test]
fn the_category_of_an_error_is_a_list_beside_its_block() {
    let main = "labcraft 1\n\nuse errors\n\nfn main(late: bool) -> (a: error, b: error) {\n    \
                a = errors.raise_if(late, instrument.no_answer, \"late\")\n    b = errors.make(io.timeout)\n}\n";
    for standard_everywhere in [false, true] {
        let drawing = drawing_of(main, &ViewState { standard_everywhere, ..ViewState::default() });
        for (name, category) in [("a", "instrument.no_answer"), ("b", "io.timeout")] {
            let placed = drawing.placed.iter().position(|node| node.name == name).unwrap();
            let node = &drawing.placed[placed];
            let group = drawing.groups.iter().find(|group| group.is_node() && group.placed == Some(placed)).unwrap();
            let at = group.shapes.iter().find_map(|shape| match shape {
                Shape::Text { x, y, runs, .. } if runs.iter().map(|run| run.text.as_str()).collect::<String>() == category => Some((*x, *y)),
                _ => None,
            });
            let Some((x, y)) = at else { panic!("{name}: {:?}", written(&group.shapes)) };
            // Once, in the colour of an error, with the arrow of a list.
            let drawn = group.shapes.iter().filter(
                |shape| matches!(shape, Shape::Text { runs, .. } if runs.iter().map(|run| run.text.as_str()).collect::<String>() == category),
            );
            assert_eq!(drawn.count(), 1, "{name}");
            let boxed = ConstantBox::category(&constant(category, Form::List), Family { base: Base::Error, dimensions: 0 });
            let paint = |shape: &Shape| match shape {
                Shape::Rect { paint, .. } | Shape::Circle { paint, .. } | Shape::Poly { paint, .. } => paint.stroke_token().or(paint.fill_token()),
                _ => None,
            };
            assert!(boxed.shapes(0, 0).iter().filter_map(paint).all(|ink| ink == "wire.error"), "{name}");
            if standard_everywhere {
                assert!(x > node.x && y < node.y + 2400, "{name}: {x} {y}");
            } else {
                // Left of the block, within its height.
                assert!(x < node.x && (node.y..node.y + node.height).contains(&y), "{name}: {x} {y}");
            }
        }
    }
}

/// Four terminals on the four places of an `errors.raise_if` (`left 4`), the fourth of an argument that `check` refuses: a
/// fifth place for its category, between the unknown argument and `err`, which keeps the last (notation 2.7, #883). By
/// hand, the places 8 apart: `late`, the message and `errR` at 8, 16 and 24, the category at 32, `err` at 40, the block 48 high;
/// with two arguments more, two places more, all three.
#[test]
fn the_category_of_an_error_has_a_place_when_the_terminals_take_them_all() {
    for (more, expected) in [("", (3200, 4800)), (", x: 1, z: 2", (4800, 6400))] {
        let main = format!(
            "labcraft 1\n\nuse errors\n\nfn main(late: bool, e: error) -> (a: error) {{\n    \
             a = errors.raise_if(late, io.timeout, \"late\", errR: e{more})\n}}\n"
        );
        let drawing = drawing_that_says(&[("main.lcf", &main)], &["LC2009"]);
        let node = drawing.placed.iter().find(|node| node.name == "a").unwrap();
        let (_, y, _, height) = node.category.as_ref().unwrap().area;
        assert_eq!((y + height / 2 - node.y, node.height), expected, "{more}");
    }
}

/// Spec 11: `node command at (40, 32) size (200, 88)` is the size of its box, its corner where the entry says, its wire at
/// the height that it has when it is not enlarged; the size of a number names nothing.
#[test]
fn a_size_in_layout_enlarges_a_text_or_an_array() {
    let main = |size: &str| {
        format!(
            "labcraft 1\n\nuse string\n\nfn main() -> (line: string, more: string) {{\n    parts = \"MEAS:VOLT:DC?\\nCONF:VOLT:DC 10\"\n    \
             line = string.concat(parts, \"A\")\n    more = string.concat(\"A\", \"B\")\n}}\n\nlayout {{\n    node parts at (40, 32){size}\n}}\n"
        )
    };
    let node = |text: &str| drawing_of(text, &ViewState::default()).placed.into_iter().find(|node| node.name == "parts").unwrap();
    let (plain, sized) = (node(&main("")), node(&main(" size (200, 88)")));
    assert_eq!((plain.height, sized.height), (1600, 8800));
    assert_eq!((plain.at, sized.at), (Some((4000, 3200)), Some((4000, 3200))));
    // `parts` is the name of the input that it feeds, so that its box starts at its corner; 8 right of it, its terminal.
    assert_eq!((sized.constant, sized.width), (Some((sized.x, sized.y, 20_000, 8800)), 20_800));
    assert_eq!(plain.constant.map(|(x, y, _, height)| (x, y, height)), Some((plain.x, plain.y + 200, 1200)));
}

/// The default of an input of the function has the shape of its type, outside, left of its square (notation 2), and its port says
/// where and as the file writes it, which a field in place opens with.
#[test]
fn the_default_of_an_input_has_its_shape() {
    let main =
        "labcraft 1\n\nfn main(armed: bool = true, query: string = \"MEAS:VOLT:DC?\") -> (a: bool, q: string) {\n    a = armed\n    q = query\n}\n";
    let drawing = drawing_of(main, &ViewState::default());
    let port = |caption: &str| drawing.ports.iter().find(|port| port.frame && port.caption == caption && !port.input).unwrap();
    let literals = ["armed", "query"].map(|caption| port(caption).literal.as_str());
    assert_eq!(literals, ["true", "\"MEAS:VOLT:DC?\""]);
    // The port is 8 inside the edge and the terminal that the box is joined to 8 outside; from its centre, its half of 3, then 8
    // to the box, 24 wide.
    let armed = port("armed");
    assert_eq!(armed.constant, Some((armed.x - 1600 - 300 - 800 - 2400, armed.y - 600, 2400, 1200)));
}

/// A box taller than the node of 16 (`node.constant_height` at 32, which its range allows) stays inside its node, its
/// terminal at its middle.
#[test]
fn a_tall_box_stays_inside_its_named_constant() {
    let mut style = crate::style::Style::default();
    style.numbers.constant_height = 3200;
    let main = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    k = 2.5\n    y = core.mul(x, k)\n}\n";
    let drawing = crate::style::scope(&std::sync::Arc::new(style), || drawing_of(main, &ViewState::default()));
    let k = drawing.placed.iter().find(|node| node.name == "k").unwrap();
    let (_, top, _, height) = k.constant.unwrap();
    assert_eq!((top, height, k.height), (k.y, 3200, 3200));
}

/// 2.7, "Moving": a named constant whose name nobody chose and that one input reads goes back onto it, in a loop too; one
/// with a chosen name does not. Its box there is the one the constant written on that input has: 12 high on the height of
/// the terminal, ending 8 before its dot (notation 3.2), as wide as `200 ms` written there.
#[test]
fn a_constant_of_one_reader_knows_its_terminal() {
    let drawing = drawing_of(NAMES, &ViewState::default());
    let home = |name: &str| drawing.placed.iter().find(|node| node.name == name).and_then(|node| node.home.clone());
    let to = ["duration", "constant", "limit", "pause"].map(|name| home(name).map(|home| home.to));
    assert_eq!(to, [Some("e1.duration".to_owned()), Some("z.b".to_owned()), None, None]);
    assert!(home("duration2").is_some());
    let duration = home("duration").unwrap();
    let reader = drawing.ports.iter().find(|port| port.input && port.name == "e1.duration").unwrap();
    let written = drawing_of(&NAMES.replace("time.wait(duration)", "time.wait(200 ms)"), &ViewState::default());
    let inline = written.ports.iter().find(|port| port.input && port.name == "e1.duration").unwrap();
    let (x, y, width, height) = inline.constant.unwrap();
    assert_eq!(height, 1200);
    assert_eq!((inline.x - x - width, inline.y - y), (300 + 800, 600));
    let (x, y, width_home, height_home) = duration.area;
    assert_eq!((reader.x - x - width_home, reader.y - y, width_home, height_home), (300 + 800, 600, width, height));
}

/// The drawing of `main.lcf` among `files`, which must check without an error. The constructions of constants are folded, as in
/// the window.
fn folded(files: &[(&str, &str)]) -> Drawing {
    let (checked, names) = checked(files);
    let errors: Vec<_> = checked.report.diagnostics().iter().filter(|diagnostic| diagnostic.severity() == labcraft_types::Severity::Error).collect();
    assert!(errors.is_empty(), "{files:?}\n{errors:?}");
    let view = ViewState { fold_constructions: true, ..ViewState::default() };
    let Drawn::Drawing(drawing) = draw(&checked, index_of(&checked, "main.lcf"), &names, &view, &DiagramLimits::default()) else { panic!() };
    drawing
}

/// Where each named constant of `main` goes back, in the order of the nodes: the input, or none.
fn homes(signature: &str, body: &str) -> Vec<Option<String>> {
    let main = format!("labcraft 1\n\nuse array\nuse time\n\nfn main{signature} {{\n{body}}}\n");
    let points = "labcraft 1\n\ntype Points = struct { values: [f64] }\n";
    let drawing = folded(&[("main.lcf", &main), ("Points.lct", points)]);
    drawing.placed.into_iter().filter(|node| !node.literal.is_empty()).map(|node| node.home.map(|home| home.to)).collect()
}

/// 2.7, "Moving": "the text comes back as it was", so a constant goes back only onto an input that holds it alone, when
/// nothing else in the text names it. No constant here has a name that somebody chose, which would keep it in its place.
#[test]
fn a_constant_goes_back_only_where_the_text_names_it_once() {
    let of_a_wait = "() -> (err: error)";
    let in_a_loop = "(delays: [duration]) -> (err: error)";
    let rows: [(&str, &str, &str, &[Option<&str>]); 16] = [
        (
            "a second name that another call reads",
            of_a_wait,
            "    duration = 200 ms\n    d = duration\n    e1 = time.wait(duration)\n    err = time.wait(d, err: e1)\n",
            &[None],
        ),
        ("a second name that nothing reads", of_a_wait, "    duration = 200 ms\n    d = duration\n    err = time.wait(duration)\n", &[None]),
        ("read by its second name alone", of_a_wait, "    duration = 200 ms\n    d = duration\n    err = time.wait(d)\n", &[None]),
        ("an output of the function", "() -> (n: f64, err: error)", "    item = 1.5\n    n = item\n    _, err = array.repeat(item, 3)\n", &[None]),
        (
            "read by the second name that an output gives, alone",
            "() -> (n: duration, err: error)",
            "    duration = 200 ms\n    n = duration\n    err = time.wait(n)\n",
            &[None],
        ),
        ("in an array, with another element", of_a_wait, "    item = 1.5\n    _, err = array.repeat([item, 2.0], 3)\n", &[None]),
        ("in an array, alone", of_a_wait, "    item = 1.5\n    _, err = array.repeat([item], 3)\n", &[None]),
        (
            "alone in an array of one call, whole in another",
            of_a_wait,
            "    item = 1.5\n    _, e1 = array.repeat([item], 3)\n    _, err = array.repeat(item, 3, err: e1)\n",
            &[None],
        ),
        (
            "in an array of a construction, beside an input that holds it alone",
            of_a_wait,
            "    item = 1.5\n    p = Points { values: [item, 2.0] }\n    _, err = array.repeat(item, 3)\n",
            &[None],
        ),
        (
            "in an `after:`",
            of_a_wait,
            "    duration = 200 ms\n    e1 = time.wait(duration)\n    err = time.wait(1 s, err: e1, after: duration)\n",
            &[None],
        ),
        (
            "its label in an `after:`",
            of_a_wait,
            "    #pause: duration = 200 ms\n    e1 = time.wait(duration)\n    err = time.wait(1 s, err: e1, after: #pause)\n",
            &[None],
        ),
        (
            "the selector of a `match`",
            of_a_wait,
            "    constant = 2\n    e1 = time.wait(1 s)\n    e2 = time.wait(2 s, err: e1)\n    err = match constant {\n        \
             1 => yield e1\n        _ => yield e2\n    }\n",
            &[None],
        ),
        (
            "read by nothing, its name bound again in a loop (R-3)",
            in_a_loop,
            "    constant = 200 ms\n    e1 = time.wait(1 s)\n    err = for constant in delays, carry e = e1 {\n        \
             e2 = time.wait(constant, err: e)\n        next e = e2\n    }\n",
            &[None],
        ),
        (
            "two of one name, each read once, one in an arm where it hides the other (R-3)",
            "(armed: bool) -> (err: error)",
            "    duration = 1 s\n    e1 = time.wait(duration)\n    err = match armed {\n        true => {\n            \
             duration = 200 ms\n            e2 = time.wait(duration, err: e1)\n            yield e2\n        }\n        \
             false => yield e1\n    }\n",
            &[Some("e1.duration"), Some("e2.duration")],
        ),
        (
            "read once, its name bound again in a loop (R-3)",
            in_a_loop,
            "    duration = 200 ms\n    e1 = time.wait(duration)\n    err = for duration in delays, carry e = e1 {\n        \
             e2 = time.wait(duration, err: e)\n        next e = e2\n    }\n",
            &[Some("e1.duration")],
        ),
        (
            "read once, two loops further in",
            of_a_wait,
            "    duration = 200 ms\n    e1 = time.wait(1 s)\n    err = for i in 0..3, carry e = e1 {\n        \
             e2 = for j in 0..2, carry f = e {\n            e3 = time.wait(duration, err: f)\n            next f = e3\n        }\n        \
             next e = e2\n    }\n",
            &[Some("e3.duration")],
        ),
    ];
    let wrong: Vec<_> = rows
        .into_iter()
        .map(|(why, signature, body, expected)| (why, homes(signature, body), expected))
        .filter(|(_, found, expected)| !found.iter().map(Option::as_deref).eq(expected.iter().copied()))
        .collect();
    assert!(wrong.is_empty(), "why, found, expected: {wrong:#?}");
}

/// Two programs that `check` refuses and that the window draws. A constant has no field: the input that reads one (`LC2006`)
/// does not hold the constant, whose value would take the place of the field. The template of a `string.format` takes no
/// constant that has a name (`LC2106`), and no command writes on it. The input that reads the constant whole takes it back.
#[test]
fn a_constant_does_not_go_back_onto_an_input_that_does_not_take_it() {
    let home = |output: &str, value: &str, line: &str| {
        let main = format!("labcraft 1\n\nuse string\nuse time\n\nfn main() -> ({output}) {{\n    constant = {value}\n    {line}\n}}\n");
        let drawing = drawing_that_says(&[("main.lcf", &main)], &["LC2006", "LC2106"]);
        drawing.placed.into_iter().find(|node| node.name == "constant").unwrap().home.map(|home| home.to)
    };
    assert_eq!(home("err: error", "200 ms", "err = time.wait(constant)"), Some("err.duration".to_owned()));
    assert_eq!(home("err: error", "200 ms", "err = time.wait(constant.x)"), None);
    assert_eq!(home("t: string", "\"V\"", "t = string.format(constant)"), None);
}

/// 2.7, "Moving": an open wire that starts from the name of a constant keeps that constant where it is, also when two bodies
/// bind the name, and nothing says which value the wire carries (`LC5006`). The open wire of another value stops nothing.
#[test]
fn a_constant_that_an_open_wire_leaves_does_not_go_back() {
    let one = "    duration = 200 ms\n    e1 = time.wait(duration)\n    err = time.wait(1 s, err: e1)\n";
    let two = "    duration = 200 ms\n    e1 = time.wait(duration)\n    err = match armed {\n        true => {\n            duration = w\n            \
               e2 = time.wait(duration, err: e1)\n            yield e2\n        }\n        false => yield e1\n    }\n";
    let home = |body: &str, from: &str, codes: &[&str]| {
        let main = format!(
            "labcraft 1\n\nuse time\n\nfn main(armed: bool, w: duration) -> (err: error) {{\n{body}}}\n\nlayout {{\n    \
             wire {from} -> ? at (220, 96)\n}}\n"
        );
        let drawing = drawing_that_says(&[("main.lcf", &main)], codes);
        drawing.placed.into_iter().find(|node| node.literal == "200 ms").unwrap().home.map(|home| home.to)
    };
    assert_eq!(home(one, "duration", &["LC5025"]), None);
    assert_eq!(home(two, "duration", &["LC5006", "LC5025"]), None);
    assert_eq!(home(one, "e1", &["LC5025"]), Some("e1.duration".to_owned()));
    assert_eq!(home(two, "w", &["LC5025"]), Some("e1.duration".to_owned()));
}

/// commands.md 9.2: a command finds a node by its name when no other line has that name, also a line that draws no node: one
/// that gives a wire a second name (`duration = w`), that reads a field (`k = step.low`) or that gives a wire to an output of
/// the function (`n = m`). The node is then named by its line. A name of one line stays the name of its node.
#[test]
fn a_node_is_named_by_its_line_when_another_line_has_its_name() {
    let second_name = "labcraft 1\n\nuse time\n\nfn main(armed: bool, w: duration) -> (err: error) {\n    duration = 200 ms\n    \
                       e1 = time.wait(duration)\n    err = match armed {\n        true => {\n            duration = w\n            \
                       e2 = time.wait(duration, err: e1)\n            yield e2\n        }\n        false => yield e1\n    }\n}\n";
    let field = "labcraft 1\n\nuse core\n\nfn main(on: bool, step: Step) -> (y: f64) {\n    k = 1.5\n    a = core.add(k, 1.0)\n    \
                 y = match on {\n        true => {\n            k = step.low\n            b = core.add(k, a)\n            yield b\n        }\n        \
                 false => yield a\n    }\n}\n";
    let output = "labcraft 1\n\nuse core\n\nfn main(on: bool, x: f64) -> (n: f64) {\n    m = match on {\n        true => {\n            \
                  n = core.neg(x)\n            yield n\n        }\n        false => yield x\n    }\n    n = m\n}\n";
    let step = ("Step.lct", "labcraft 1\n\ntype Step = struct { low: f64 }\n");
    let rows: [(&str, &[(u32, &str)]); 3] = [
        (second_name, &[(6, "@6"), (7, "e1"), (8, "err"), (11, "e2")]),
        (field, &[(6, "@6"), (7, "a"), (8, "y"), (11, "b")]),
        (output, &[(6, "m"), (8, "@8")]),
    ];
    for (main, expected) in rows {
        let drawing = drawing_that_says(&[("main.lcf", main), step], &[]);
        let mut names: Vec<(u32, &str)> = drawing.placed.iter().map(|node| (node.line, node.name.as_str())).collect();
        names.sort_unstable();
        assert_eq!(names, expected, "{main}");
    }
}

/// 2.7, "Size": an enlarged array tells each element it shows, a line of 16 each from the top of its box, and the
/// element as written, and its `+`; 64 high holds 4 lines: 3 elements of 3, or 3 of 6 and `…`.
#[test]
fn an_enlarged_array_tells_its_elements() {
    let main = |values: &str| {
        format!(
            "labcraft 1\n\nfn main() -> (y: [f64]) {{\n    k = [{values}]\n    y = k\n}}\n\nlayout {{\n    node k at (40, 32) size (80, 64)\n}}\n"
        )
    };
    let array = |values: &str| drawing_of(&main(values), &ViewState::default()).placed.into_iter().find(|node| node.name == "k").unwrap();
    let three = array("1.0, 2.0, 3.5");
    let found = three.array.clone().unwrap();
    let (x, y, width, _) = three.constant.unwrap();
    let expected: Vec<_> = ["1.0", "2.0", "3.5"]
        .iter()
        .enumerate()
        .map(|(line, literal)| crate::ElementBox {
            area: (x, y + 1600 * line as i64, width, 1600),
            literal: (*literal).to_owned(),
            opening: crate::Opening::Field,
        })
        .collect();
    // The `+`, a square of 10, 2 under the left of the box of 64.
    assert_eq!((found.elements, found.count, found.plus, found.element_ty), (expected, 3, (x, y + 6400 + 200, 1000, 1000), "f64".to_owned()));
    let six = array("1.0, 2.0, 3.0, 4.0, 5.0, 6.0").array.unwrap();
    assert_eq!((six.elements.len(), six.count), (3, 6));
}

/// A node that the file places above and left of the frame moves the whole drawing (`shift`): the lines of an enlarged
/// array, its `+` and the category of an `errors.make` move with their boxes.
#[test]
fn the_boxes_of_a_node_move_with_the_drawing() {
    let main = "labcraft 1\n\nuse errors\n\nfn main() -> (y: [f64], b: error) {\n    b = errors.make(io.timeout)\n    k = [1.0, 2.0]\n    y = k\n}\n\n\
                layout {\n    node b at (-200, -120)\n    node k at (-120, -80) size (80, 48)\n}\n";
    let drawing = drawing_of(main, &ViewState::default());
    let k = drawing.placed.iter().find(|node| node.name == "k").unwrap();
    let (x, y, _, height) = k.constant.unwrap();
    let array = k.array.clone().unwrap();
    assert_eq!(array.elements.first().map(|element| (element.area.0, element.area.1)), Some((x, y)));
    assert_eq!((array.plus.0, array.plus.1), (x, y + height + 200));
    let b = drawing.placed.iter().find(|node| node.name == "b").unwrap();
    let category = b.category.clone().unwrap().area;
    // Left of its block, on its height.
    assert!(category.0 + category.2 <= b.x && category.1 >= b.y && category.1 + category.3 <= b.y + b.height, "{category:?} {b:?}");
}

/// `main` with `k`, an array of `count` elements `0.5`, `1.5`…, in a box 80 wide and 80 high: 5 lines.
fn array_of(count: usize) -> String {
    let values: Vec<String> = (0..count).map(|index| format!("{index}.5")).collect();
    format!(
        "labcraft 1\n\nfn main() -> (y: [f64]) {{\n    k = [{}]\n    y = k\n}}\n\nlayout {{\n    node k at (40, 32) size (80, 80)\n}}\n",
        values.join(", ")
    )
}

/// The texts of the group of the node `name`.
fn texts_of_node(drawing: &Drawing, name: &str) -> Vec<String> {
    let placed = drawing.placed.iter().position(|node| node.name == name).unwrap();
    let group = drawing.groups.iter().find(|group| group.placed == Some(placed) && group.is_node()).unwrap();
    written(&group.shapes).into_iter().map(|runs| runs.into_iter().map(|(text, _)| text).collect()).collect()
}

/// 2.7, "Size": in the window, an enlarged array whose 40 elements do not hold in its 5 lines draws none of them in its
/// box; its 40 lines scroll, each element at its place as if the box showed them all. An export, and an array that holds,
/// keep their box as it was: 4 elements and `…`.
#[test]
fn an_enlarged_array_that_does_not_hold_scrolls_in_the_window() {
    let window = ViewState { scrolling: true, ..ViewState::default() };
    let drawn = drawing_of(&array_of(40), &window);
    let k = drawn.placed.iter().find(|node| node.name == "k").unwrap();
    let (x, y, width, height) = k.constant.unwrap();
    let array = k.array.clone().unwrap();
    let scroll = array.scroll.clone().unwrap();
    assert_eq!((scroll.area, scroll.rows.len(), array.elements.len(), array.count), ((x, y, width, height), 40, 40, 40));
    assert_eq!(array.elements.last().map(|element| (element.area, element.literal.as_str())), Some(((x, y + 1600 * 39, width, 1600), "39.5")));
    // Each line its place and its element, the place as wide as the last one, `39`.
    assert_eq!(written(&scroll.rows[12]).into_iter().map(|runs| runs[0].0.clone()).collect::<Vec<_>>(), ["12", "12.5"]);
    assert!(!texts_of_node(&drawn, "k").iter().any(|text| text.contains(".5") || text == "…"), "{:?}", texts_of_node(&drawn, "k"));
    // The column of the places: the bracket 4 and the padding 4, the 2 cells of `39` at 9 (1233 × 900 / 2048 each, 10.84
    // for two), a step of the grid 8.
    assert_eq!(array.places, (x, y, 400 + 400 + 1084 + 800, height));
    // An export: the box as before, its last line `…`.
    let export = drawing_of(&array_of(40), &ViewState::default());
    let k = export.placed.iter().find(|node| node.name == "k").unwrap().array.clone().unwrap();
    assert_eq!((k.scroll, k.elements.len()), (None, 4));
    // The places of 4 elements, `0` to `3`: one cell, 5.42.
    assert_eq!(k.places.2, 400 + 400 + 542 + 800);
    assert!(texts_of_node(&export, "k").iter().any(|text| text == "…"));
    // Five elements hold in five lines.
    let five = drawing_of(&array_of(5), &window).placed.into_iter().find(|node| node.name == "k").unwrap().array.unwrap();
    assert_eq!((five.scroll, five.elements.len()), (None, 5));
}

/// 2.7, "Size": 256 lines at most, however many elements: of 300, the lines of 255 and a last `…`.
#[test]
fn an_array_that_scrolls_has_256_lines_at_most() {
    let drawn = drawing_of(&array_of(300), &ViewState { scrolling: true, ..ViewState::default() });
    let array = drawn.placed.into_iter().find(|node| node.name == "k").unwrap().array.unwrap();
    let scroll = array.scroll.unwrap();
    assert_eq!((scroll.rows.len(), array.elements.len(), array.count), (256, 255, 300));
    assert_eq!(written(&scroll.rows[255]), [vec![("…".to_owned(), "ink.muted")]]);
}

/// 2.7, "Size": 256 lines of 16 fit in 4096, including the final `…`; 4080 fits only 255 lines.
#[test]
fn an_enlarged_array_that_fits_all_256_lines_does_not_scroll() {
    let window = ViewState { scrolling: true, ..ViewState::default() };
    let source = array_of(300);
    let drawn = drawing_of(&source.replace("size (80, 80)", "size (80, 4096)"), &window);
    let array = drawn.placed.iter().find(|node| node.name == "k").unwrap().array.as_ref().unwrap();
    assert!(array.scroll.is_none(), "all 256 lines fit in the box");
    assert_eq!(array.elements.len(), 255);
    assert_eq!(texts_of_node(&drawn, "k").last().map(String::as_str), Some("…"));

    let drawn = drawing_of(&source.replace("size (80, 80)", "size (80, 4080)"), &window);
    let array = drawn.placed.into_iter().find(|node| node.name == "k").unwrap().array.unwrap();
    assert!(array.scroll.is_some(), "only 255 lines fit in the box");
}

/// Where the lines of an array that scrolls go, worked out by hand for 40 lines of 16 in a box of 80 at (0, 0): they go
/// up 640 - 80 = 560 at most; the track is 2 from the top and 12 from the bottom, 66 long, 3 wide, 1.6 from the right; the
/// thumb 66 × 80 / 640 = 8.25 long, and 57.75 of track for 560 of lines.
#[test]
fn the_lines_of_an_array_that_scrolls_go_where_the_bar_says() {
    let scroll = crate::ArrayScroll { area: (0, 0, 8000, 8000), rows: vec![Vec::new(); 40] };
    assert_eq!((scroll.most(), scroll.clamped(-5), scroll.clamped(99_999)), (56_000, 0, 56_000));
    assert_eq!((scroll.shown(0), scroll.shown(800), scroll.shown(56_000)), (0..5, 0..6, 35..40));
    // The first line, half out of the box, then out of it.
    assert_eq!((scroll.visible((0, 0, 8000, 1600), 800), scroll.visible((0, 0, 8000, 1600), 1600)), (Some((0, 0, 8000, 800)), None));
    // The eighth line, below the box, comes in at its bottom; the third, above it, at its top; the fifth stays.
    assert_eq!((scroll.showing(0, 7), scroll.showing(4800, 2), scroll.showing(4800, 4)), (4800, 3200, 4800));
    assert_eq!(scroll.track(), (7540, 200, 300, 6600));
    assert_eq!((scroll.thumb(0), scroll.thumb(56_000)), ((7540, 200, 300, 825), (7540, 5975, 300, 825)));
    // 33 of thumb: 33 × 560 / 57.75 = 320.
    assert_eq!(scroll.dragged(0, 3300), 32_000);
    // A click below the thumb, a box down; above it, a box up.
    assert_eq!((scroll.paged(0, 5000), scroll.paged(8000, 100), scroll.paged(0, 500)), (8000, 0, 0));
}

/// What the port of the input `name`, of the arm `arm` for a `yield`, says.
fn input_port<'d>(drawing: &'d crate::Drawing, name: &str, arm: &str) -> &'d crate::Port {
    let found = drawing.ports.iter().find(|port| port.input && port.name == name && port.arm == arm);
    found.unwrap_or_else(|| panic!("no input {name} of the arm `{arm}`"))
}

fn type_of(drawing: &crate::Drawing, port: &crate::Port) -> Option<String> {
    port.ty.and_then(|ty| drawing.types.get(ty)).cloned()
}

/// Notation 2.5 and 2.6: what a body gives its structure holds the constant that the text writes, in its box, or its hole, as an
/// input of a node; by the text alone (decision of the owner, 2026-12-20, #741).
#[test]
fn an_input_of_a_structure_says_what_it_holds() {
    let main = "labcraft 1\n\nfn main(x: f64, on: bool) -> (y: f64, z: f64) {\n    y = match on {\n        true => yield ?\n        false => yield 1.5\n    }\n    z, _, _ = loop carry s = 0.5, carry t: bool = ?, carry u = x {\n        next s = 2.5\n        next t = ?\n        next u = x\n        until false\n    }\n}\n";
    let drawing = drawing_that_says(&[("main.lcf", main)], &["LC2101"]);
    let constant = |text: &str| Holds::Constant(text.to_owned());
    for (name, arm, holds, literal, ty) in [
        ("y", "true", Holds::Hole, "?", "f64"),
        ("y", "false", constant("1.5"), "1.5", "f64"),
        ("z.next.s", "", constant("2.5"), "2.5", "f64"),
        ("z.next.t", "", Holds::Hole, "?", "bool"),
        ("z.until", "", constant("false"), "false", "bool"),
    ] {
        let port = input_port(&drawing, name, arm);
        assert_eq!((&port.holds, port.literal.as_str()), (&holds, literal), "{name} {arm}");
        assert_eq!(type_of(&drawing, port).as_deref(), Some(ty), "{name} {arm}");
        assert!(port.constant.is_some(), "{name} {arm} draws its box");
    }
    assert_eq!(input_port(&drawing, "z.next.u", "").holds, Holds::Wire);
    // A hole where a carry starts is of the type that the text gives the carry.
    assert_eq!(type_of(&drawing, input_port(&drawing, "z.t", "")).as_deref(), Some("bool"));
    // The hole of an `until` says no type, and takes a `bool`.
    let hole = drawing_that_says(
        &[("main.lcf", "labcraft 1\n\nfn main(x: f64) -> (z: f64) {\n    z = loop carry s = x {\n        next s = x\n        until ?\n    }\n}\n")],
        &["LC2101"],
    );
    let until = input_port(&hole, "z.until", "");
    assert_eq!((type_of(&hole, until).as_deref(), until.opening), (Some("bool"), Opening::List));
}

/// Notation 2.7: the type written in a generic call is that of its inputs of that variable, whatever they hold, so that an
/// empty one opens the list of a boolean and the field of a number with its unit (#741, the trial of 2026-12-20).
#[test]
fn a_type_written_in_a_call_is_that_of_its_inputs() {
    let call = |call: &str, name: &str| {
        let main = format!("labcraft 1\n\nuse core\nuse notifier\n\nfn main() -> () {{\n    n = {call}\n}}\n");
        let drawing = drawing_that_says(&[("main.lcf", &main)], &["LC2101", "LC3007", "LC3019"]);
        let port = input_port(&drawing, name, "");
        (type_of(&drawing, port), port.opening, port.unit.clone())
    };
    let bool_list = (Some("bool".to_owned()), Opening::List, None);
    assert_eq!(call("notifier.new<bool>()", "n.initial"), bool_list);
    assert_eq!(call("notifier.new<bool>(?)", "n.initial"), bool_list);
    assert_eq!(call("notifier.new<bool>(true)", "n.initial").0.as_deref(), Some("bool"));
    assert_eq!(call("notifier.new<f64[V]>()", "n.initial"), (Some("f64[V]".to_owned()), Opening::Field, Some("V".to_owned())));
    assert_eq!(call("core.eq<bool>(?, ?)", "n.b"), bool_list);
    // With no type written, nothing says it.
    assert_eq!(call("notifier.new()", "n.initial").0, None);
}

/// The drawing of `p = P { values: … }` in a function of input `item`, `P` a struct whose one field has the type `ty`.
fn construction(ty: &str, values: &str) -> Drawing {
    let main = format!("labcraft 1\n\nfn main(item: f64) -> () {{\n    p = P {{ values: {values} }}\n}}\n");
    let p = format!("labcraft 1\n\ntype P = struct {{ values: {ty} }}\n");
    let f = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let verdict = "labcraft 1\n\ntype Verdict = enum { Pass, Fail }\n";
    folded(&[("main.lcf", &main), ("P.lct", &p), ("f.lcf", f), ("Verdict.lct", verdict)])
}

/// Notation 3.1: a construction is folded when every field is a constant. An array that reads `item`, at any depth, is none:
/// the construction keeps its input, and the wire of `item` ends there.
#[test]
fn a_construction_whose_array_reads_a_value_shows_its_wire() {
    for (ty, values) in
        [("[f64]", "[item, 2.0]"), ("[f64]", "[2.0, item]"), ("[f64]", "[item]"), ("[[f64]]", "[[item]]"), ("[[f64]]", "[[1.0], [2.0, item]]")]
    {
        let drawing = construction(ty, values);
        let start = wire_into(&drawing, "p.values").and_then(|wire| wire.from.as_deref());
        assert_eq!(start, Some("fn.item"), "{values}");
    }
}

/// Notation 3.1: a construction whose arrays hold constants alone is folded: it has no input, and nothing leaves `item`.
#[test]
fn a_construction_whose_arrays_hold_constants_is_folded() {
    for (ty, values) in
        [("[f64]", "[1.0, 2.0]"), ("[[f64]]", "[[1.0], [2.0, 3.0]]"), ("[Verdict]", "[Verdict.Pass, Verdict.Fail]"), ("[fn(f64) -> (f64)]", "[f, f]")]
    {
        let drawing = construction(ty, values);
        let inputs: Vec<&str> = drawing.ports.iter().filter(|port| port.input).map(|port| port.name.as_str()).collect();
        assert!(inputs.is_empty(), "{values}: {inputs:?}");
        assert!(drawing.groups.iter().all(|group| group.wire.is_none()), "{values}");
    }
}

/// The drawing of `s = Settings { … }` with `fields`, which may hold holes (`LC2101`), as `view` asks.
fn settings(fields: &str, view: &ViewState) -> Drawing {
    let main = format!("labcraft 1\n\nfn main() -> () {{\n    s = Settings {{ {fields} }}\n}}\n");
    let ty = "labcraft 1\n\ntype Settings = struct { name: string, gain: f64, limits: [f64], enabled: bool }\n";
    drawing_seen(&[("main.lcf", &main), ("Settings.lct", ty)], &["LC2101"], view)
}

/// The inputs of the one node of a drawing, and whether it is folded.
fn inputs_and_fold(drawing: &Drawing) -> (Vec<&str>, Option<bool>) {
    let inputs = drawing.ports.iter().filter(|port| port.input && port.placed == Some(0)).map(|port| port.name.as_str()).collect();
    (inputs, drawing.placed[0].folded)
}

/// The four fields of `Settings`, in the order that its type declares them.
const FIELDS: [&str; 4] = ["s.name", "s.gain", "s.limits", "s.enabled"];
const CONSTANTS: &str = "name: \"a\", gain: 1.0, limits: [0.0, 5.0], enabled: true";

/// Notation 3.1 (#963): a hole is no constant, in an array of a field either, so a construction that has one is its block, one
/// input per field, and has nothing to fold; without one, it is folded.
#[test]
fn a_construction_with_a_hole_shows_an_input_per_field() {
    let window = ViewState { fold_constructions: true, ..ViewState::default() };
    for fields in [
        "name: \"a\", gain: ?, limits: [0.0, 5.0], enabled: true",
        "name: \"a\", gain: 1.0, limits: [?, 5.0], enabled: true",
        "name: \"a\", gain: 1.0, limits: [0.0, ?], enabled: true",
        "name: ?, gain: ?, limits: ?, enabled: ?",
    ] {
        let drawing = settings(fields, &window);
        assert_eq!(inputs_and_fold(&drawing), (FIELDS.to_vec(), None), "{fields}");
        assert!(drawing.placed[0].has_a_hole, "{fields}");
    }
    let folded = settings(CONSTANTS, &window);
    assert_eq!(inputs_and_fold(&folded), (Vec::new(), Some(true)));
    assert!(!folded.placed[0].has_a_hole);
}

/// Notation 3.1 and 2.1 (#963): a construction of constants unfolded by its key is the block that an exported image shows, and
/// says that it can be folded; the key of another node changes nothing.
#[test]
fn a_construction_of_constants_unfolds_by_its_key() {
    let window = |unfolded: &str| ViewState { fold_constructions: true, unfolded: [unfolded.to_owned()].into(), ..ViewState::default() };
    let mut unfolded = settings(CONSTANTS, &window("s"));
    assert_eq!(inputs_and_fold(&unfolded), (FIELDS.to_vec(), Some(false)));
    let exported = settings(CONSTANTS, &ViewState::default());
    assert_eq!(inputs_and_fold(&exported), (FIELDS.to_vec(), None));
    unfolded.placed[0].folded = None;
    assert_eq!(unfolded, exported);
    assert_eq!(inputs_and_fold(&settings(CONSTANTS, &window("t"))), (Vec::new(), Some(true)));
}

/// `Placed::times_named`: the line `n = k` names `k` once, whether `n` is an output of the function or not, and each read of
/// `n` names it once more. The line `n = 5.0`, which is the node itself, names it once when `n` is an output.
#[test]
fn a_line_that_binds_an_output_to_a_constant_names_it_once() {
    for (outputs, body, expected) in [
        ("n: f64", "    k = 1.5\n    n = k\n", 1),
        ("n: f64, z: f64", "    k = 1.5\n    n = k\n    z = core.add(n, 1.0)\n", 2),
        ("z: f64", "    k = 1.5\n    n = k\n    z = core.add(n, 1.0)\n", 2),
        ("n: f64, m: f64", "    k = 1.5\n    n = k\n    m = n\n", 2),
        ("n: f64", "    n = 5.0\n", 1),
        ("n: f64, z: f64", "    n = 5.0\n    z = core.add(n, 1.0)\n", 2),
    ] {
        let main = format!("labcraft 1\n\nuse core\n\nfn main() -> ({outputs}) {{\n{body}}}\n");
        let drawing = drawing_of(&main, &ViewState::default());
        let constant = drawing.placed.iter().find(|node| !node.literal.is_empty()).unwrap();
        assert_eq!(constant.times_named, expected, "{main}");
    }
}
