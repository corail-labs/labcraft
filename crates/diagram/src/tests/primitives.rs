//! The blocks of the primitives drawn from their files, `core.call`, `bytes` and `ui` (spec A.1, A.2, notation 3.2), and
//! what stands at the terminal of a side that has no other.

use labcraft_check::primitive_blocks;

use super::constants::written;
use super::{block_sized, checked, drawing_of, drawing_with, graph};
use crate::graph::{Base, Builder, Family, Kind};
use crate::shape::Shape;
use crate::size::{Sized, Sizer};

/// The size of the node `key` of `main.lcf`, compact.
fn sized_in(main: &str, key: &str) -> Sized {
    let (checked, names) = checked(&[("main.lcf", main), ("session.lct", super::SESSION)]);
    assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
    let graph = graph(&checked, &names, "main.lcf");
    let node = graph.nodes.iter().find(|node| node.key == key).unwrap_or_else(|| panic!("no {key}"));
    Sizer::new(false).size(node, None, None)
}

/// The texts of a node, each with its runs joined.
fn said(shapes: &[Shape]) -> Vec<String> {
    written(shapes).into_iter().map(|runs| runs.into_iter().map(|(text, _)| text).collect()).collect()
}

/// Notation 3.2: a constant on a side of one terminal is in the middle of the block, 40 wide, so about 20, moved just enough
/// to go half its height, 6, past the lead on both sides; its box is 12 high, its top 10 below the edge or its bottom 8 above
/// it. What it reaches right of the block is counted.
#[test]
fn a_constant_alone_on_its_side_is_in_the_middle_of_the_block() {
    const S: &str = "fn s(command: string) -> (n: i64) {\n    n = 1\n}\n";
    for (side, top) in [("bottom", 4000 + 1000), ("top", -800 - 1200)] {
        for (place, text) in [(2, "MEAS:VOLT:DC?"), (1, "MEAS:VOLT:DC?"), (4, "MEAS:VOLT:DC?"), (2, "a"), (4, "a"), (1, "*IDN?")] {
            if (side, place) == ("top", 1) {
                // The place of the `after:` terminal.
                continue;
            }
            let sized = block_sized(S, &format!("r = s(\"{text}\")"), &format!("\nterminals {{\n    top 4\n    {side} {place} command\n}}\n"));
            let (x, y, width, height) = sized.constants[0].unwrap();
            let lead = 800 * place;
            assert_eq!((y, height, sized.inputs[0].0), (top, 1200, lead), "{side} {place} {text}");
            let (least, most) = (lead + 600 - width, lead - 600);
            let expected = (2000 - width / 2).min(most).max(least);
            assert_eq!(x, expected, "{side} {place} {text}: {width}");
            assert!(sized.left >= -x && sized.right >= x + width - 4000, "{side} {place} {text}: {} {}", sized.left, sized.right);
        }
    }
    // The long one, wider than the block, is centred on it and passes both edges by as much; the short one, at the last place,
    // is as far left as its lead allows.
    let at = |place: u32, text: &str| {
        let sized = block_sized(S, &format!("r = s(\"{text}\")"), &format!("\nterminals {{\n    bottom {place} command\n}}\n"));
        let (x, _, width, _) = sized.constants[0].unwrap();
        (-x, x + width - 4000)
    };
    let (left, right) = at(2, "MEAS:VOLT:DC?");
    assert!(left > 0 && (left - right).abs() <= 1, "{left} {right}");
    assert_eq!(at(4, "a").1, 3200 + 600 - 4000);
}

/// Notation 3.2: the terminals of the side count, not the constants: with a second one, wired or not, or the `after:` of the
/// top side, a constant has its right end half its height, 6, past its terminal.
#[test]
fn a_constant_beside_another_terminal_ends_on_its_own() {
    const P: &str = "fn p(a: f64, b: f64) -> (n: i64) {\n    n = 1\n}\n";
    let end = |sized: &Sized, input: usize| sized.constants[input].map(|(x, _, width, _)| x + width);
    for side in ["top", "bottom"] {
        let section = format!("\nterminals {{\n    top 4\n    {side} 2 a\n    {side} 3 b\n}}\n");
        assert_eq!(end(&block_sized(P, "r = p(1.5, v)", &section), 0), Some(1600 + 600), "{side}");
        assert_eq!(end(&block_sized(P, "r = p(v, 1.5)", &section), 1), Some(2400 + 600), "{side}");
    }
    const ONE: &str = "fn p(a: f64) -> (n: i64) {\n    n = 1\n}\n";
    assert_eq!(end(&block_sized(ONE, "r = p(1.5, after: v)", "\nterminals {\n    top 2 a\n}\n"), 0), Some(1600 + 600));
    let below = block_sized(ONE, "r = p(1.5, after: v)", "\nterminals {\n    bottom 1 a\n}\n").constants[0].unwrap();
    assert_eq!(below.0, 800 - 600, "the `after:` is on the other side: {below:?}");
}

/// Notation 3.2: the function of `core.call` is alone on the first line, and the lines of the function that it calls follow
/// as a block of that function has them, the `err` pair last: the first output is at 16, never at 8. Five lines make the block
/// 48 high, one place more than the four of its file.
#[test]
fn the_outputs_of_a_call_start_from_the_second_place() {
    let call = |ty: &str, given: &str, bound: &str| {
        sized_in(
            &format!("labcraft 1\n\nuse core\n\nfn main(f: {ty}, x: f64, e: error, s: session) -> () {{\n    {bound} = core.call(f{given})\n}}\n"),
            "y",
        )
    };
    let left = |ys: &[i64]| ys.iter().map(|&y| (0, y)).collect::<Vec<_>>();
    let right = |ys: &[i64]| ys.iter().map(|&y| (4000, y)).collect::<Vec<_>>();
    for (ty, given, bound, height, inputs, outputs) in [
        ("fn(f64) -> (f64)", ", x", "y", 4000, left(&[800, 1600]), right(&[1600])),
        ("fn() -> (f64)", "", "y", 4000, left(&[800]), right(&[1600])),
        ("fn(f64, error) -> (f64, error)", ", x, e", "y, _", 4000, left(&[800, 1600, 3200]), right(&[1600, 3200])),
        ("fn(f64) -> (f64, f64, f64)", ", x", "y, _, _", 4000, left(&[800, 1600]), right(&[1600, 2400, 3200])),
        (
            "fn(f64, f64, f64, error) -> (f64, f64, error)",
            ", x, x, x, e",
            "y, _, _",
            4800,
            left(&[800, 1600, 2400, 3200, 4000]),
            right(&[1600, 2400, 4000]),
        ),
        // The `f64` goes on the place that the session leaves free above its own, as on a block of that function.
        ("fn(session, f64) -> (f64, session)", ", s, x", "y, _", 4000, left(&[800, 2400, 1600]), right(&[1600, 2400])),
    ] {
        let sized = call(ty, given, bound);
        assert_eq!((sized.width, sized.height), (4000, height), "{ty}");
        assert_eq!((sized.inputs, sized.outputs), (inputs, outputs), "{ty}");
    }
}

/// Spec A.2, notation 3.2: `bytes` has the ordinary block; bytes go straight through on the first line, what is read from them
/// is on the second, and `bytes.concat` has one place per value.
#[test]
fn the_primitives_of_bytes_have_their_blocks() {
    let main = |line: &str| format!("labcraft 1\n\nuse bytes\n\nfn main(data: bytes) -> () {{\n    {line}\n}}\n");
    let read = sized_in(&main("y, _ = bytes.read_u16(data, 0)"), "y");
    assert_eq!((read.width, read.height), (4000, 4000));
    assert_eq!(read.inputs, [(0, 800), (0, 1600), (0, 2400), (0, 3200)]);
    assert_eq!(read.outputs, [(4000, 1600), (4000, 3200)]);
    for (line, place) in
        [("y = bytes.len(data)", 2), ("y = bytes.to_array(data)", 2), ("y, _ = bytes.slice(data)", 1), ("y, _ = bytes.from_u8(7)", 1)]
    {
        assert_eq!(sized_in(&main(line), "y").outputs[0], (4000, 800 * place), "{line}");
    }
    let concat = sized_in(&main("y = bytes.concat(data, data, data)"), "y");
    assert_eq!((concat.width, concat.height, concat.outputs[0]), (4000, 3200, (4000, 800)));
}

const PANEL: &str = "labcraft 1

use ui

fn main(shown: element f64) -> () {
    a = ui.get(level)
    b = ui.set(measured_current, a)
    c = ui.set(shown, b)
    d = ui.get(stop)
}

panel {
    control level: numeric(default: 1.5)
    control stop: switch(default: false)
    indicator measured_current: numeric
}
";

/// Notation 3.2: a node of `ui` is 40 × 24, its value on the first line; the icon is that of the kind of its element, that of a
/// front panel when the caller gives the element; the name of the element is centred under the block, cut at 14 cells, in the
/// small text (9), whose line is 10.48 high, 5 below the edge, past the outline of a node at fault, so it reserves 16. The wires go round it.
#[test]
fn a_node_of_ui_shows_the_kind_and_the_name_of_its_element() {
    let (found, names) = checked(&[("main.lcf", PANEL)]);
    let graph = graph(&found, &names, "main.lcf");
    let kinds: Vec<(&str, Option<&str>)> = graph
        .nodes
        .iter()
        .filter_map(|node| match &node.kind {
            Kind::Ui { operation, shown_by, .. } => Some((operation.as_str(), *shown_by)),
            _ => None,
        })
        .collect();
    assert_eq!(kinds, [("get", Some("numeric")), ("set", Some("numeric")), ("set", None), ("get", Some("switch"))]);
    for (key, name) in [("a", "level"), ("b", "measured_curr…"), ("c", "shown"), ("d", "stop")] {
        let sized = sized_in(PANEL, key);
        assert_eq!((sized.width, sized.height, sized.below), (4000, 2400, 1600), "{key}");
        assert_eq!(sized.outputs, [(4000, 800)], "{key}");
        // Sized here without its icon, the block shows its name; the name of the element comes last.
        assert_eq!(said(&sized.shapes).last().map(String::as_str), Some(name), "{key}");
        let (x, y, width, height) = sized.caption.unwrap();
        assert!((2 * x + width - 4000).abs() <= 1, "{key}: {x} {width}");
        assert_eq!((y, height), (2400 + 500, 1048), "{key}");
        assert!(sized.left >= -x && sized.right >= x + width - 4000, "{key}");
    }
    let drawing = drawing_of(PANEL);
    // What the wires go round, each name under its block: the walls are measured from the corner of the body, the boxes from
    // that of the drawing.
    let walls = &drawing.bodies[0].walls;
    for node in &drawing.placed {
        let (x, y, width, height) = node.element_box.unwrap();
        assert_eq!((y, height), (node.y + 2900, 1048), "{}", node.key);
        let under = walls.iter().any(|&(left, top, across, down)| {
            (across, down) == (4000, 2400) && walls.contains(&(left + x - node.x, top + y - node.y, width, height))
        });
        assert!(under, "{}: {walls:?}", node.key);
    }
    // Each icon once: a `numeric` read, one written, a front panel written, a `switch` read.
    assert_eq!(drawing.icons.len(), 4);
}

/// Notation 3.1: in standard view, the header of a node of `ui` has the colour of its block, and no name is under it.
#[test]
fn a_node_of_ui_keeps_its_colour_in_standard_view() {
    let (checked, names) = checked(&[("main.lcf", PANEL)]);
    let graph = graph(&checked, &names, "main.lcf");
    let node = graph.nodes.iter().find(|node| node.key == "a").unwrap();
    let sized = Sizer::new(true).size(node, None, None);
    let block = primitive_blocks::block(labcraft_check::PrimitiveLibrary::Ui, "get").unwrap();
    let (header, _) = crate::colour::Inks::header(&block.colours).unwrap();
    assert!(super::fills(&sized).contains(&header), "{:?}", super::fills(&sized));
    assert_eq!(sized.caption, None);
    assert_eq!(said(&sized.shapes)[0], "ui.get level");
}

/// Notation 5: the square of a function reference that passes an edge holds its `ƒ`, in the fill of a node, and a pin on each
/// side takes the place of the terminal, from the edge of the square, half of 12, to the far side of a terminal: the other
/// shapes of the square are as before. Its ink is 8.4 high: a size of 840 × 2048 / 1982 = 867 (rounded down); the baseline
/// 565 × 867 / 2048 = 239 under the middle, the start 600 × 867 / 2048 = 254 left of it, one cell of 1233 × 867 / 2048 = 522.
#[test]
fn the_square_of_a_function_holds_its_sign() {
    let drawing =
        drawing_with(&[("main.lcf", "labcraft 1\n\nuse core\n\nfn main(f: fn(f64) -> (f64), x: f64) -> (y: f64) {\n    y = core.call(f, x)\n}\n")]);
    let glyphs: Vec<(i64, i64, u32, i64, &str)> = drawing
        .loose
        .iter()
        .chain(drawing.groups.iter().flat_map(|group| &group.shapes))
        .filter_map(|shape| match shape {
            Shape::Text { x, y, size, width, runs, .. } if runs.iter().any(|run| run.text == "ƒ") => Some((*x, *y, *size, *width, runs[0].token)),
            _ => None,
        })
        .collect();
    let port = drawing.ports.iter().find(|port| port.frame && port.caption == "f").unwrap();
    let edge = drawing.bodies[0].frame.0;
    assert!(glyphs.contains(&(edge - 254, port.y + 239, 867, 522, "node.fill")), "{glyphs:?} {edge} {}", port.y);
    // That one, and the terminal of the call.
    assert_eq!(glyphs.len(), 2, "{glyphs:?}");
}

/// Notation 3.2, 4.2: the outline of a node at fault, 3 from its block and 2 thick, leaves the name under a node of `ui`
/// whole, and the dashed box of one that the panel does not have.
#[test]
fn the_outline_of_a_fault_is_clear_of_the_name_of_the_element() {
    let past = crate::style::mark_around() + crate::style::mark_width() / 2;
    let main = PANEL.replace("ui.get(level)", "ui.get(gone)");
    let (checked, names) = checked(&[("main.lcf", &main)]);
    let graph = graph(&checked, &names, "main.lcf");
    for (key, boxed) in [("a", true), ("b", false)] {
        let node = graph.nodes.iter().find(|node| node.key == key).unwrap();
        let sized = Sizer::new(false).size(node, None, None);
        let (_, top, _, height) = sized.caption.unwrap();
        let drawn = sized.shapes.iter().any(|shape| matches!(shape, Shape::Rect { y, paint, .. } if paint.dashed && (*y - top).abs() <= 1));
        assert_eq!(drawn, boxed, "{key}: {:?}", sized.shapes);
        assert!(top - crate::style::outline() / 2 > sized.height + past, "{key}: {top}");
        assert!(top + height + crate::style::outline() / 2 <= sized.height + sized.below, "{key}");
    }
}

/// `neutral` (commands.md 9.7) takes their colours away from `core.call`, `bytes` and `ui`, as from the blocks of a library,
/// and leaves the D of `core` its own.
#[test]
fn neutral_blocks_have_no_colour_but_the_d() {
    let main = "labcraft 1\n\nuse bytes\nuse core\nuse ui\n\nfn main(f: fn(f64) -> (f64), x: f64, data: bytes) -> () {\n    a = core.call(f, x)\n    b = bytes.len(data)\n    c = ui.set(level, a)\n    d = core.neg(c)\n}\n\npanel {\n    indicator level: numeric\n}\n";
    let (checked, names) = checked(&[("main.lcf", main)]);
    let coloured = |neutral_blocks: bool| -> Vec<(String, bool)> {
        let graph = super::graph_appearing(&checked, &names, "main.lcf", &crate::Appearance { neutral_blocks, ..Default::default() });
        let block = |kind: &Kind<'_>| match kind {
            Kind::Call { block, .. } | Kind::Ui { block, .. } => block.as_ref().map(|block| block.colours.fill.is_some()),
            _ => None,
        };
        graph.nodes.iter().filter_map(|node| Some((node.key.clone(), block(&node.kind)?))).collect()
    };
    let wanted = |a: bool| [("a", a), ("b", a), ("c", a), ("d", true)].map(|(key, fill)| (key.to_owned(), fill)).to_vec();
    assert_eq!((coloured(false), coloured(true)), (wanted(true), wanted(false)));
}

/// Notation 3.1, 3.2 and 4.1: with nothing wired, an output of a primitive has the family that its table gives it, as a call
/// draws it once added and as `Help` and the ghost of the palette draw it: the `err` of `time.wait` and of `time.elapsed` is an
/// error, the `duration` of `time.elapsed` a number. `core.mul` gives its type from what reaches it, so its output stays unknown.
#[test]
fn the_outputs_of_a_primitive_alone_have_the_family_of_their_type() {
    let main = "labcraft 1\n\nuse core\nuse time\n\nfn main(x: f64) -> (y: f64) {\n    y = x\n}\n";
    let (checked, mut names) = checked(&[("main.lcf", main)]);
    let index = super::index_of(&checked, "main.lcf");
    let file = &checked.files[index];
    let statement = crate::graph::function_of(file).unwrap().id;
    let mut outputs_alone = |library: labcraft_check::PrimitiveLibrary, call: &str| {
        let name = names.intern(call);
        let (graph, _, _) = Builder::new(&checked, file, &names).call_alone(labcraft_check::Meaning::Primitive { library, name }, statement).unwrap();
        graph.nodes[0].outputs.iter().map(|terminal| terminal.family).collect::<Vec<_>>()
    };
    let number = Family { base: Base::Number, dimensions: 0 };
    assert_eq!(outputs_alone(labcraft_check::PrimitiveLibrary::Time, "wait"), [Family::ERROR]);
    assert_eq!(outputs_alone(labcraft_check::PrimitiveLibrary::Time, "elapsed"), [number, Family::ERROR]);
    assert_eq!(outputs_alone(labcraft_check::PrimitiveLibrary::Queue, "close"), [Family::ERROR]);
    assert_eq!(outputs_alone(labcraft_check::PrimitiveLibrary::Core, "mul"), [Family { base: Base::Unknown, dimensions: 0 }]);

    // The places, as `call_drawing` draws the block that Help and the palette show. Worked out from the `terminals` sections of
    // the files: `left 4` gives four places, 800 apart, the first at 1600 and the last at 4000, and the block is 4000 wide, its
    // left side at 1100 and its right at 5100. `time.elapsed` has `right 1 duration`, so its duration is on the first place; the
    // `err` pair, an input and an output, is on the last place of the block, in a straight line.
    let (left, right, first, last) = (1100, 5100, 1600, 4000);
    // The (x, y) of the terminals of the inputs, then of the outputs, each sorted.
    type Places = (Vec<(i64, i64)>, Vec<(i64, i64)>);
    let places = |call: &str| -> Places {
        let drawing = crate::call_drawing(&checked, index, &names, call, &crate::ViewState::default(), &crate::DiagramLimits::default());
        let drawing = drawing.unwrap_or_else(|| panic!("no drawing of {call}"));
        let (mut inputs, mut outputs) = (Vec::new(), Vec::new());
        for port in drawing.ports.iter().filter(|port| port.placed == Some(0) && !port.order && !port.latent) {
            if port.input { inputs.push((port.x, port.y)) } else { outputs.push((port.x, port.y)) }
        }
        inputs.sort_unstable();
        outputs.sort_unstable();
        (inputs, outputs)
    };
    assert_eq!(places("time.wait"), (vec![(left, first), (left, last)], vec![(right, last)]));
    assert_eq!(places("time.elapsed"), (vec![(left, first), (left, last)], vec![(right, first), (right, last)]));
    assert_eq!(places("queue.close"), (vec![(left, first), (left, last)], vec![(right, last)]));
}
