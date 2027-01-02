//! A wire over the edge of the function (notation 2.5 and 2.6, "A terminal made by a wire"; #1501): what shows during the drag is what the drop writes,
//! and which edge answers. The heights are worked out by hand, from the grid of 8 and the 24 between two terminals of an edge.

use super::*;
use crate::asking::Asks;
use crate::wiring::{State, Wiring};

/// `y.b` holds a constant, `gain` is read, and `y` gives the output of its name.
const ADDED: &str = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    gain = core.abs(x)
    y = core.add(gain, 2.0)
}

layout {
    frame size (560, 360)
    input x at 40
    output y at 48
    node gain at (80, 24)
    node y at (280, 24)
}
";

/// [`ADDED`] once the drop is written, by hand: the input `b` at 152, or the output `result` at 152.
fn written(input: bool) -> String {
    if input {
        ADDED
            .replace("x: f64)", "x: f64, b: f64 = 2.0)")
            .replace("gain, 2.0", "gain, b")
            .replace("    input x at 40\n", "    input x at 40\n    input b at 152\n")
    } else {
        let text = ADDED.replace("(y: f64)", "(y: f64, result: f64)").replace("gain", "result");
        text.replace("    output y at 48\n", "    output y at 48\n    output result at 152\n")
    }
}

/// The left edge of the function, its right edge, and the height of its origin, in units.
fn edges(drawn: &Drawing) -> (f32, f32, f32) {
    let (left, _, right, _) = signature::function_frame(drawn).expect("a frame");
    (left, right, drawn.bodies[0].origin.1 as f32 / 100.0)
}

/// A wire from the terminal `name`, led to `at` at 100 %.
fn led(drawn: &Drawing, (name, input): (&str, bool), at: Pos2, rules: Rules) -> Wiring {
    let from = port_named(drawn, name, input);
    let mut wiring = Wiring::new(drawn, from, wiring::centre(&drawn.ports[from]), State::Dragging).expect("a wire");
    wiring.lead(drawn, at, 1.0, &|_| true);
    wiring.end_on_the_square(drawn, rules);
    wiring
}

fn making(wiring: &Wiring) -> bool {
    matches!(wiring.asks, Some(Asks::Function(_)))
}

/// The wire ends, during the drag, where the terminal made is in the drawing of the text written; and the drop asks that text.
#[test]
fn what_shows_is_what_the_drop_writes() {
    let drawn = drawing(ADDED, &ViewState::default());
    let (left, right, origin) = edges(&drawn);
    for (name, input, made, to) in [("y.b", true, "input b", "y.b"), ("gain", false, "output result", "output result")] {
        let at = Pos2::new(if input { left + 3.0 } else { right - 3.0 }, origin + 149.0);
        let wiring = led(&drawn, (name, input), at, Rules::default());
        let end = wiring.notch.expect("it ends on the square");
        let after = drawing(&written(input), &ViewState::default());
        let caption = made.split(' ').nth(1).unwrap();
        let port = after.ports.iter().find(|port| port.frame && port.placed.is_none() && port.caption == caption).expect("the terminal made");
        let (left_after, right_after, origin_after) = edges(&after);
        let from_edge = |x: f32, (left, right): (f32, f32)| x - if input { left } else { right };
        let there = wiring::centre(port);
        assert_eq!(from_edge(end.x, (left, right)), from_edge(there.x, (left_after, right_after)), "{made}");
        assert_eq!((end.y - origin, there.y - origin_after), (152.0, 152.0), "{made}");

        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = drag_with(&ctx, &mut canvas, (wiring::centre(&drawn.ports[port_named(&drawn, name, input)]), at), 1.0, &Shown::default());
        let expected = Intent::MakeTerminal {
            terminal: made.to_owned(),
            ty: "f64".to_owned(),
            from: if input { "b" } else { "gain" }.to_owned(),
            to: to.to_owned(),
            arm: None,
            default: input.then(|| "2.0".to_owned()),
            replace: input,
            y: Some(152),
        };
        assert_eq!(intents, vec![expected], "{made}");
        assert!(canvas.wiring.is_some_and(|wiring| wiring.state == State::Asked && wiring.notch == Some(end)), "it shows until the drawing comes");
    }
}

/// With "Replace only with Alt", the square shows with Alt only, and the reason without; an output replaces nothing. A type that is not known shows its
/// reason, with Alt too.
#[test]
fn what_is_refused_shows_before_the_drop() {
    let drawn = drawing(ADDED, &ViewState::default());
    let (left, right, origin) = edges(&drawn);
    let on = |x: f32| Pos2::new(x, origin + 149.0);
    for (name, input, x, needs_alt) in [("y.a", true, left, true), ("y.b", true, left, true), ("gain", false, right, false)] {
        for alt in [false, true] {
            let rules = Rules { replace_with_alt: true, alt, ..Rules::default() };
            let wiring = led(&drawn, (name, input), on(x), rules);
            let refusal = wiring.asks.as_ref().expect("an edge").refusal(&drawn.ports[wiring.from], rules);
            assert_eq!(refusal.is_some(), needs_alt && !alt, "{name}, {alt}");
            assert_eq!(wiring.notch.is_none(), refusal.is_some(), "{name}, {alt}");
        }
    }
    let unknown = drawing(&ADDED.replace("core.add(gain, 2.0)", "core.select(true, ?, ?)"), &ViewState::default());
    let rules = Rules { alt: true, ..Rules::default() };
    let wiring = led(&unknown, ("y.if_true", true), Pos2::new(edges(&unknown).0, edges(&unknown).2 + 149.0), rules);
    let refusal = wiring.asks.as_ref().expect("an edge").refusal(&unknown.ports[wiring.from], rules).expect("a reason");
    assert_eq!(refusal.message, "Its type is not known: add the terminal from the edge of the frame");
}

/// The edge of the other side, a terminal of the function and its square take it before the edge, and a wire that Ctrl took makes nothing.
#[test]
fn the_edge_answers_on_its_side_past_the_terminals() {
    let drawn = drawing(ADDED, &ViewState::default());
    let (left, right, origin) = edges(&drawn);
    let of = |from: (&str, bool), at: (f32, f32)| led(&drawn, from, Pos2::new(at.0, origin + at.1), Rules::default());
    assert!(!making(&of(("y.b", true), (right, 149.0))) && !making(&of(("gain", false), (left, 149.0))));
    // The terminal of `x` is at 40, 8 inside of the edge, and takes a wire within 12: 11.3 from it, then 12.8.
    for (y, takes) in [(40.0, false), (48.0, false), (50.0, true)] {
        let wiring = of(("y.b", true), (left, y));
        assert_eq!((making(&wiring), wiring.over.is_none()), (takes, takes), "{y}");
    }
    let taken = Wiring::taking(&drawn, port_named(&drawn, "y.a", true), Pos2::new(right, origin + 149.0));
    let mut taken = taken.expect("the end of the wire of `gain`");
    taken.lead(&drawn, Pos2::new(right, origin + 149.0), 1.0, &|_| true);
    assert!(!making(&taken));
}

/// Of the edge of the function and that of a structure near it, both within reach at a small zoom, the nearer one answers: for a wire that goes into
/// the structure, out of it, and for the output of a loop, which its `next` would take on the edge of the function.
#[test]
fn between_two_edges_the_nearer_one_answers() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = loop carry s = 0.0 {\n        next s = x\n        until true\n    }\n    y = loop {\n        w = core.add(x, ?)\n        last w\n        until true\n    }\n}\n\nlayout {\n    frame size (900, 1200)\n    frame y size (600, 900)\n    input x at 1160\n    output y at 1160\n    node a at (760, 40)\n    node y at (32, 200)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let (left, _, origin) = edges(&drawn);
    let near = drawn.placed.iter().find(|node| node.name == "y").expect("the loop").x as f32 / 100.0;
    assert_eq!(near - left, 32.0, "where its entry places it");
    let mut answered = 0;
    for from in [("w.b", true), ("a.next.s", true), ("a", false)] {
        // 6 points at 25 % are 24 units: 12.8 and 19.2 from the two edges.
        for (away, of_the_function) in [(12.8, true), (19.2, false)] {
            let index = drawn.ports.iter().position(|port| port.name == from.0 && port.input == from.1 && !port.notch).expect("the terminal");
            let mut wiring = Wiring::new(&drawn, index, wiring::centre(&drawn.ports[index]), State::Dragging).expect("a wire");
            wiring.lead(&drawn, Pos2::new(left + away, origin + 700.0), 0.25, &|_| true);
            assert!(wiring.over.is_none(), "{from:?} at {away}: no terminal near");
            assert_eq!(making(&wiring), of_the_function, "{from:?} at {away}");
            let of_the_structure = wiring.entry.is_some() || matches!(wiring.asks, Some(Asks::Input(_)));
            assert_eq!(of_the_structure, !of_the_function, "{from:?} at {away}: one edge alone");
            answered += 1;
        }
    }
    assert_eq!(answered, 6);
}

/// What makes no terminal there: an `after:`, a value that a structure gives its body, a terminal of the function.
#[test]
fn the_other_terminals_make_nothing() {
    let text =
        "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: f64) {\n    y = for v in xs {\n        w = core.neg(v)\n        last w\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    for (index, port) in drawn.ports.iter().enumerate() {
        let made = signature::made_by_wire(&drawn, index);
        let of_the_body = port.frame && !port.input;
        let expected = port.placed.is_some() && !port.name.is_empty() && !port.order && !of_the_body && port.never.is_empty();
        assert_eq!(made.is_some(), expected, "{}", port.name);
    }
}

/// A constant that no input has as its default (spec 4): an array with a hole. A `?` in a text is no hole.
#[test]
fn a_constant_that_is_no_default_is_refused() {
    let refused = "What it holds is no constant that an input can have as its default";
    for (held, element, why) in [("0..3", "i", None), ("[1.0, ?]", "v", Some(refused)), ("[1.0, 2.0]", "v", None), ("[\"a?\", \"1..2\"]", "v", None)]
    {
        let text = format!("labcraft 1\n\nfn main(x: f64) -> (y: f64) {{\n    y = for {element} in {held} {{\n        last x\n    }}\n}}\n");
        let drawn = drawing(&text, &ViewState::default());
        let index = port_named(&drawn, &format!("y.{element}"), true);
        let made = signature::made_by_wire(&drawn, index).expect("an input");
        assert_eq!(made.err().map(|refusal| refusal.message).as_deref(), why, "{held}");
    }
}
