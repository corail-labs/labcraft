//! The squares of the inputs and the outputs of the function, and the defaults outside of its frame (#1259; notation 2, 2.4 and 2.6):
//! the square slides along its edge, a click on it selects, and a wire starts from the terminal inside (#1497); the box of a default does there
//! what it does on any terminal.

use super::discs::marked;
use super::scrolling::button;
use super::*;
use crate::menu::Target;

/// `low` and `high` have a default, `reading` has none.
const LIMITS: &str = "labcraft 1

use core

fn main(reading: f64, low: f64 = 220.0, high: f64 = 240.0) -> (y: bool) {
    a = core.ge(reading, low)
    b = core.le(reading, high)
    y = core.and(a, b)
}
";

/// The terminal of the function of this caption, its square, and the box of its default.
fn of(drawn: &Drawing, caption: &str) -> (Pos2, Rect, Option<Rect>) {
    let port = drawn.ports.iter().find(|port| port.frame && port.placed.is_none() && port.caption == caption).expect("a terminal");
    (wiring::centre(port), fields::units(port.square.expect("a square")), port.constant.map(fields::units))
}

/// A click on any part of the square, outside of the frame too, selects the terminal, and no square of a structure.
#[test]
fn a_click_on_the_square_selects_the_terminal() {
    let drawn = drawing(LIMITS, &ViewState::default());
    for (caption, name) in [("reading", "input reading"), ("low", "input low"), ("y", "output y")] {
        let (_, square, _) = of(&drawn, caption);
        for across in [square.left() + 1.0, square.center().x, square.right() - 1.0] {
            let (ctx, mut canvas) = canvas_of(&drawn);
            let (_, intents) = click_with(&ctx, &mut canvas, Pos2::new(across, square.center().y), 1.0, egui::Modifiers::NONE, &Shown::default());
            assert!(intents.contains(&selecting(&[], &[], &[name])), "{caption} at {across}: {intents:?}");
            assert!(canvas.square_focus.is_none(), "{caption}");
        }
    }
}

/// [`LIMITS`] with its terminals placed: two off the grid of 8, and far enough from each other for a slide of 48.
const PLACED: &str = "
layout {
    input reading at 40
    input low at 200
    input high at 283
    output y at 101
}
";

fn placed() -> Arc<Drawing> {
    drawing(&format!("{LIMITS}{PLACED}"), &ViewState::default())
}

/// A drag of the square moves the terminal, whatever is held, its outer half too, and draws no wire: down by 48, to the place on the grid of 8
/// nearest there, 283 + 48 = 331 to 328 and 101 + 48 = 149 to 152. So do its name and the box of its default.
#[test]
fn a_drag_on_the_square_slides_it() {
    let drawn = placed();
    let shown = Shown::default();
    let held = [egui::Modifiers::NONE, egui::Modifiers::ALT, egui::Modifiers::COMMAND];
    for (caption, name, y) in [("low", "input low", 248), ("high", "input high", 328), ("y", "output y", 152)] {
        let (_, square, default) = of(&drawn, caption);
        let on_it = [square.center(), square.left_center() + Vec2::new(1.0, 0.0), square.right_center() - Vec2::new(1.0, 0.0)];
        for (from, held) in on_it.into_iter().flat_map(|at| held.map(|held| (at, held))).chain(default.map(|area| (area.center(), held[0]))) {
            let (ctx, mut canvas) = canvas_of(&drawn);
            let intents = drag_holding(&ctx, &mut canvas, (from, from + Vec2::new(30.0, 48.0)), 1.0, held, &shown);
            assert_eq!(intents, vec![Intent::MoveTerminal { terminal: name.to_owned(), y }], "{caption} from {from:?}, {held:?}");
        }
    }
}

/// A wire starts at the terminal inside, at 100 %, at 50 % and at 40 %, the smallest zoom that draws the terminals (`zoom.coarse`), where the
/// square slides too. With Alt the terminal slides, as its square.
#[test]
fn a_wire_starts_at_the_terminal_inside_at_each_zoom() {
    let drawn = placed();
    let shown = Shown::default();
    let sides = [("high", "input high", "a.b", 328), ("y", "output y", "a", 152)];
    for zoom in [1.0, 0.5, 0.4] {
        for (caption, name, other, y) in sides {
            let (centre, square, _) = of(&drawn, caption);
            let is_output = caption == "y";
            let end = port_of(&drawn, other, !is_output);
            let dragged = |from: Pos2, to: Pos2, held: egui::Modifiers| {
                let (ctx, mut canvas) = canvas_of(&drawn);
                canvas.set_viewport(zoom, Vec2::ZERO);
                frame_shown(&ctx, &mut canvas, 0.5, Vec::new(), &shown);
                let on_screen = |at: Pos2| canvas.rect.min + at.to_vec2() * zoom;
                let (from, to) = (on_screen(from), on_screen(to));
                drag_holding(&ctx, &mut canvas, (from, to), 1.0, held, &shown)
            };
            let wire = if is_output { wiring_of("a", "output y", true) } else { wiring_of("high", "a.b", true) };
            assert_eq!(dragged(centre, end, egui::Modifiers::NONE), vec![wire], "{caption} at {zoom}");
            let slid = vec![Intent::MoveTerminal { terminal: name.to_owned(), y }];
            let down = Vec2::new(0.0, 48.0);
            assert_eq!(dragged(square.center(), square.center() + down, egui::Modifiers::NONE), slid, "{caption} at {zoom}");
            assert_eq!(dragged(centre, centre + down, egui::Modifiers::ALT), slid, "{caption} at {zoom}");
        }
    }
}

/// A click on the square selects its input or output, whatever a click on a terminal does, and a second one starts no wire.
#[test]
fn a_click_on_the_square_starts_no_wire() {
    let drawn = placed();
    for (caption, name) in [("reading", "input reading"), ("low", "input low"), ("y", "output y")] {
        let (_, square, _) = of(&drawn, caption);
        for click_terminal in [ClickTerminal::SelectThenWire, ClickTerminal::Wire, ClickTerminal::Select] {
            let (ctx, mut canvas) = canvas_of(&drawn);
            let shown = Shown { click_terminal, ..Shown::default() };
            let selected = selecting(&[], &[], &[name]);
            let (_, intents) = click_with(&ctx, &mut canvas, square.center(), 1.0, egui::Modifiers::NONE, &shown);
            assert!(intents.contains(&selected), "{caption}, {click_terminal:?}: {intents:?}");
            let shown = Shown { click_terminal, ..showing(&selected) };
            click_with(&ctx, &mut canvas, square.center(), 5.0, egui::Modifiers::NONE, &shown);
            assert!(canvas.wiring.is_none(), "{caption}, {click_terminal:?}");
        }
    }
}

/// A wire under way ends on the whole square, by a drop or by a click.
#[test]
fn a_wire_ends_on_the_square() {
    let drawn = placed();
    let from = port_of(&drawn, "a.b", true);
    let square = of(&drawn, "high").1;
    for at in [square.center(), square.left_center() + Vec2::new(1.0, 0.0)] {
        let (ctx, mut canvas) = canvas_of(&drawn);
        assert_eq!(drag_with(&ctx, &mut canvas, (from, at), 1.0, &Shown::default()), vec![wiring_of("high", "a.b", true)]);
        let (ctx, mut canvas) = canvas_of(&drawn);
        let shown = Shown { click_terminal: ClickTerminal::Wire, ..Shown::default() };
        click_with(&ctx, &mut canvas, from, 1.0, egui::Modifiers::NONE, &shown);
        assert!(canvas.wiring.is_some());
        let (_, intents) = click_with(&ctx, &mut canvas, at, 5.0, egui::Modifiers::NONE, &shown);
        assert!(intents.contains(&wiring_of("high", "a.b", true)), "{intents:?}");
    }
}

/// Pressed and released at its height, or nearly, a terminal stays, on the grid (200) or off it (283, 101), and so does one that Escape puts
/// back; its square is then drawn where it was.
#[test]
fn a_square_put_back_writes_nothing() {
    let drawn = placed();
    let shown = Shown::default();
    for caption in ["low", "high", "y"] {
        let from = of(&drawn, caption).1.center();
        for across in [Vec2::new(40.0, 0.0), Vec2::new(-40.0, 3.0), Vec2::new(40.0, -3.0)] {
            let (ctx, mut canvas) = canvas_of(&drawn);
            let intents = drag_holding(&ctx, &mut canvas, (from, from + across), 1.0, egui::Modifiers::NONE, &shown);
            assert_eq!(intents, Vec::new(), "{caption}, {across:?}");
        }
        let (ctx, mut canvas) = canvas_of(&drawn);
        let away = egui::Event::PointerMoved(Pos2::new(1.0, 1.0));
        frame_shown(&ctx, &mut canvas, 0.8, vec![away.clone()], &shown);
        let still = frame_shown(&ctx, &mut canvas, 0.9, Vec::new(), &shown).0;
        let to = from + Vec2::new(0.0, 48.0);
        frame_shown(&ctx, &mut canvas, 1.0, vec![egui::Event::PointerMoved(from), button(from, true)], &shown);
        frame_shown(&ctx, &mut canvas, 1.1, vec![egui::Event::PointerMoved(to)], &shown);
        frame_shown(&ctx, &mut canvas, 1.2, vec![egui::Event::PointerMoved(to)], &shown);
        assert!(canvas.sliding.is_some(), "{caption}");
        let mut intents = frame_shown(&ctx, &mut canvas, 1.3, vec![key(egui::Key::Escape, egui::Modifiers::NONE)], &shown).2;
        assert!(canvas.sliding.is_none(), "{caption}");
        intents.extend(frame_shown(&ctx, &mut canvas, 1.4, vec![button(to, false)], &shown).2);
        intents.extend(frame_shown(&ctx, &mut canvas, 1.5, vec![away], &shown).2);
        assert_eq!(intents, Vec::new(), "{caption}");
        let drawn_again = frame_shown(&ctx, &mut canvas, 3.0, Vec::new(), &shown).0;
        assert!(still.iter().map(|shape| &shape.shape).eq(drawn_again.iter().map(|shape| &shape.shape)), "{caption}");
    }
}

/// Two inputs that the file puts 4 apart, whose squares overlap: a press takes the one whose middle is the nearer.
#[test]
fn of_two_squares_near_each_other_the_nearer_is_taken() {
    let drawn = drawing(
        "labcraft 1\n\nuse core\n\nfn main(x: f64, k: f64) -> (y: f64) {\n    y = core.add(x, k)\n}\n\nlayout {\n    input x at 80\n    input k at 84\n}\n",
        &ViewState::default(),
    );
    for (caption, name, y) in [("x", "input x", 128), ("k", "input k", 136)] {
        let from = of(&drawn, caption).1.center();
        for held in [egui::Modifiers::NONE, egui::Modifiers::SHIFT] {
            let (ctx, mut canvas) = canvas_of(&drawn);
            let (_, intents) = click_with(&ctx, &mut canvas, from, 1.0, held, &Shown::default());
            assert!(intents.contains(&selecting(&[], &[], &[name])), "{caption}, {held:?}: {intents:?}");
        }
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = drag_holding(&ctx, &mut canvas, (from, from + Vec2::new(0.0, 49.0)), 1.0, egui::Modifiers::NONE, &Shown::default());
        assert_eq!(intents, vec![Intent::MoveTerminal { terminal: name.to_owned(), y }], "{caption}");
    }
}

/// A new drawing during the drag, where the input is 16 lower: it goes where the pointer says, 200 + 48, so 32 from where it is drawn now.
#[test]
fn a_drag_goes_on_over_a_drawing_where_the_square_has_moved() {
    let drawn = placed();
    let shown = Shown::default();
    let (ctx, mut canvas) = canvas_of(&drawn);
    let from = of(&drawn, "low").1.center();
    let to = from + Vec2::new(0.0, 48.0);
    frame_shown(&ctx, &mut canvas, 1.0, vec![egui::Event::PointerMoved(from), button(from, true)], &shown);
    frame_shown(&ctx, &mut canvas, 1.1, vec![egui::Event::PointerMoved(to)], &shown);
    canvas.set_drawing(drawing(&format!("{LIMITS}{}", PLACED.replace("low at 200", "low at 216")), &ViewState::default()), false);
    frame_shown(&ctx, &mut canvas, 1.2, vec![egui::Event::PointerMoved(to)], &shown);
    assert_eq!(canvas.sliding.as_ref().map(|sliding| (sliding.y, sliding.by())), Some((248, 32.0)));
    let intents = frame_shown(&ctx, &mut canvas, 1.3, vec![button(to, false)], &shown).2;
    assert_eq!(intents, vec![Intent::MoveTerminal { terminal: "input low".to_owned(), y: 248 }]);
}

/// The mark of an error on a wire that moves with the square is not left where the wire was; that of another wire stays, and so does each
/// one while an input of no error slides.
#[test]
fn only_the_marks_of_what_moves_hide() {
    let drawn = marked(
        "labcraft 1\n\nuse core\n\nfn main(name: string, x: f64) -> (y: bool) {\n    a = core.abs(name)\n    b = core.neg(x)\n    y = core.not(b)\n}\n\nlayout {\n    input name at 40\n    input x at 200\n    node a at (160, 24)\n    node b at (160, 184)\n    node y at (320, 184)\n}\n",
        &ViewState::default(),
    );
    let of_a_wire = |from: &str| {
        let routes: Vec<_> =
            drawn.groups.iter().filter_map(|group| group.wire.as_ref()).filter(|wire| wire.value == from).flat_map(|wire| &wire.readers).collect();
        let draws = |shape: &labcraft_diagram::Shape| matches!(shape, labcraft_diagram::Shape::Wire { points, .. } if routes.iter().any(|(_, route)| route == points));
        drawn.marks.iter().position(|mark| mark.shapes.iter().any(draws)).unwrap_or_else(|| panic!("no mark on {from}: {:?}", drawn.marks))
    };
    let (moving, still) = (of_a_wire("name"), of_a_wire("b"));
    assert_ne!(moving, still);
    for (caption, hidden) in [("name", true), ("x", false)] {
        let port = drawn.ports.iter().position(|port| port.frame && port.placed.is_none() && port.caption == caption).expect("the input");
        let mut sliding = crate::edge::Sliding::square(&drawn, port, 0.0).expect("it slides");
        sliding.set_at(&drawn, 48.0);
        let square = sliding.square.as_ref().expect("its square");
        assert_eq!(square.stands_for(crate::edge::Part::Mark(moving)), hidden, "{caption}");
        assert!(!square.stands_for(crate::edge::Part::Mark(still)), "{caption}");
    }
}

/// An element parameter has no square: a drag on its mark, which no wire leaves, does not slide it, with Alt or not; one on its name does.
#[test]
fn an_element_parameter_keeps_its_gestures() {
    let drawn = drawing(
        "labcraft 1\n\nuse ui\n\nfn main(x: f64, shown: element f64) -> () {\n    put = ui.set(shown, x)\n}\n\nlayout {\n    input x at 40\n    input shown at 120\n}\n",
        &ViewState::default(),
    );
    let port = drawn.ports.iter().find(|port| port.frame && port.caption == "shown").expect("the element");
    assert!(port.square.is_none());
    let mark = wiring::centre(port);
    let name = mark + Vec2::new(18.0, 0.0);
    assert!(crate::signature::terminal_by_name(&drawn, name).is_some(), "its name is right of its mark");
    let moved = vec![Intent::MoveTerminal { terminal: "input shown".to_owned(), y: 168 }];
    for (from, held, expected) in
        [(mark, egui::Modifiers::NONE, Vec::new()), (mark, egui::Modifiers::ALT, Vec::new()), (name, egui::Modifiers::NONE, moved)]
    {
        let (ctx, mut canvas) = canvas_of(&drawn);
        let mut intents = drag_holding(&ctx, &mut canvas, (from, from + Vec2::new(0.0, 48.0)), 1.0, held, &Shown::default());
        intents.retain(|intent| matches!(intent, Intent::MoveTerminal { .. }));
        assert_eq!(intents, expected, "{from:?}, {held:?}");
    }
}

/// A double-click on the box of the default edits it there; the menu of the box is that of its terminal, with "Make required".
#[test]
fn the_box_of_the_default_is_edited_and_made_required_where_it_stands() {
    let drawn = drawing(LIMITS, &ViewState::default());
    let default = of(&drawn, "low").2.expect("a default");
    assert!(default.right() < drawn.bodies[0].frame.0 as f32 / 100.0, "outside of the frame");
    let (ctx, mut canvas) = canvas_of(&drawn);
    double_click(&ctx, &mut canvas, default.center(), 1.0);
    assert!(canvas.field.is_some(), "a field on the default");
    for at in [default.center(), of(&drawn, "low").1.center()] {
        let (target, menu) = menus::right_clicked(&drawn, at);
        assert!(matches!(target, Target::Terminal(_)), "{target:?}");
        let required = menu.iter().flatten().find(|line| line.entry == crate::menu::Entry::MakeRequired).expect("Make required");
        assert!(required.why.is_none(), "{required:?}");
    }
}

/// All that stands outside is the default: a click on its box, its line or its terminal selects the input, a second one starts no wire,
/// a double-click edits it, a right-click opens the menu of the input. So does the `?` of an input without a default, whose field opens
/// empty and whose "Make required" is greyed.
#[test]
fn what_stands_outside_is_the_default_for_every_gesture() {
    let drawn = drawing(LIMITS, &ViewState::default());
    let edge = drawn.bodies[0].frame.0 as f32 / 100.0;
    for (caption, name, text) in [("low", "input low", "220.0"), ("reading", "input reading", "")] {
        let (_, square, default) = of(&drawn, caption);
        let default = default.expect("a box outside");
        // Its box, its line, its terminal, 8 from the edge.
        for across in [default.center().x, default.right() + 4.0, edge - 8.0] {
            let at = Pos2::new(across, square.center().y);
            let (ctx, mut canvas) = canvas_of(&drawn);
            let (_, intents) = click_with(&ctx, &mut canvas, at, 1.0, egui::Modifiers::NONE, &Shown::default());
            let selected = selecting(&[], &[], &[name]);
            assert!(intents.contains(&selected), "{caption} at {across}: {intents:?}");
            click_with(&ctx, &mut canvas, at, 5.0, egui::Modifiers::NONE, &showing(&selected));
            assert!(canvas.wiring.is_none(), "{caption} at {across}");
            let (ctx, mut canvas) = canvas_of(&drawn);
            double_click(&ctx, &mut canvas, at, 1.0);
            assert_eq!(canvas.field.as_ref().map(|field| field.text.as_str()), Some(text), "{caption} at {across}");
            // Shift adds the input to the selection.
            let (ctx, mut canvas) = canvas_of(&drawn);
            let with_y = showing(&selecting(&[], &[], &["output y"]));
            let (_, intents) = click_with(&ctx, &mut canvas, at, 1.0, egui::Modifiers::SHIFT, &with_y);
            let Some(Intent::Select(both)) = intents.last() else { panic!("{caption} at {across}: {intents:?}") };
            assert_eq!(both.terminals.len(), 2, "{caption} at {across}: {both:?}");
            // A drag, with Alt too, moves the terminal.
            for held in [egui::Modifiers::NONE, egui::Modifiers::ALT] {
                let (ctx, mut canvas) = canvas_of(&drawn);
                let intents = drag_holding(&ctx, &mut canvas, (at, at + Vec2::new(0.0, 160.0)), 1.0, held, &Shown::default());
                let moved = matches!(intents.as_slice(), [Intent::MoveTerminal { terminal, .. }] if terminal == name);
                assert!(moved, "{caption} at {across}, {held:?}: {intents:?}");
            }
            // A wire drawn back from an input of a node ends there, as on the square.
            let (ctx, mut canvas) = canvas_of(&drawn);
            let intents = drag_with(&ctx, &mut canvas, (port_of(&drawn, "b.b", true), at), 1.0, &Shown::default());
            assert!(matches!(intents.as_slice(), [Intent::Wire { from, .. }] if from == caption), "{caption} at {across}: {intents:?}");
            let (target, menu) = menus::right_clicked(&drawn, at);
            assert!(matches!(target, Target::Terminal(_)), "{target:?}");
            let required = menu.iter().flatten().find(|line| line.entry == crate::menu::Entry::MakeRequired).expect("Make required");
            assert_eq!(required.why.is_some(), text.is_empty(), "{caption}: {required:?}");
        }
    }
}

/// The pin of a terminal that the file places stands outside, 4 past its square, or past what stands there.
#[test]
fn the_pin_stands_past_what_is_outside() {
    let drawn =
        drawing(&format!("{LIMITS}\nlayout {{\n    input reading at 40\n    input low at 200\n    output y at 80\n}}\n"), &ViewState::default());
    let pin = |caption: &str| {
        let at = drawn.ports.iter().position(|port| port.frame && port.placed.is_none() && port.caption == caption).unwrap();
        crate::pins::terminal_area(&drawn, at).expect("a pin")
    };
    assert_eq!(pin("reading").right(), of(&drawn, "reading").2.unwrap().left() - 4.0);
    assert_eq!(pin("low").right(), of(&drawn, "low").2.unwrap().left() - 4.0);
    assert_eq!(pin("y").left(), of(&drawn, "y").1.right() + 4.0);
}
