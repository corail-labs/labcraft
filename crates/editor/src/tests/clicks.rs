//! A wire by clicks (notation 2.7, "A wire by clicks", "The first `after:` of a node"; decisions of the owner,
//! 2026-12-17). What is expected is worked out by hand from those rules: a click on a terminal starts a wire, a click on
//! the empty canvas puts a bend on the grid of 8 of its frame, a click on a terminal that takes it ends it with its bends
//! as `via`, in units of its frame; a click on one that refuses it says why and the wire goes on; a second click on the
//! terminal it starts from, and Escape, give it up; a click on a node is no bend; with the setting on `select`, a click
//! only selects. The bends are given on the grid of the frame of the function, whose origin the drawing says.

use super::*;

/// The canvas of `WIRED` at 100 % from the corner of the drawing, after its first frame.
fn wired_canvas(shown: &Shown) -> (egui::Context, Canvas, Arc<Drawing>) {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawing = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawing.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), shown);
    (ctx, canvas, drawing)
}

/// A click at `at`, alone, from `time`: what it asks for.
fn tap(ctx: &egui::Context, canvas: &mut Canvas, at: Pos2, time: f64, shown: &Shown) -> Vec<Intent> {
    click_with(ctx, canvas, at, time, egui::Modifiers::NONE, shown).1
}

/// A point of the frame of the function on its grid, `(x, y)` in units from its origin, as a point of the canvas.
fn on_grid(drawing: &Drawing, (x, y): (i64, i64)) -> Pos2 {
    let origin = drawing.bodies.first().map_or((0, 0), |body| body.origin);
    Pos2::new((origin.0 + x * 100) as f32 / 100.0, (origin.1 + y * 100) as f32 / 100.0)
}

/// Below every node of the drawing, in units of the frame of the function, on its grid: where the canvas is empty.
fn below(drawing: &Drawing) -> i64 {
    let origin = drawing.bodies.first().map_or(0, |body| body.origin.1);
    let bottom = drawing.placed.iter().map(|node| node.y + node.height).max().unwrap_or(0);
    ((bottom - origin) / 100 / 8 + 4) * 8
}

fn wired(from: &str, to: &str, replace: bool, routes: Vec<(String, Vec<(i64, i64)>)>) -> Intent {
    Intent::Wire {
        from: from.to_owned(),
        to: to.to_owned(),
        arm: None,
        replace,
        accept_mismatch: false,
        routes,
        branch: false,
        through: Vec::new(),
        open: None,
    }
}

/// A click on an output, two on the empty canvas, one on an input: one wire, its two bends its `via`, in the order of the
/// clicks.
#[test]
fn a_click_on_an_output_two_on_the_canvas_and_one_on_an_input_make_a_wire_with_its_bends() {
    let shown = on_wire();
    let (ctx, mut canvas, drawing) = wired_canvas(&shown);
    let low = below(&drawing);
    tap(&ctx, &mut canvas, port_of(&drawing, "x", false), 1.0, &shown);
    assert!(canvas.wiring_by_clicks());
    // Off the grid: each bend lands on it.
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, low)) + Vec2::new(2.0, 3.0), 2.0, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (96, low + 16)) - Vec2::new(3.0, 2.0), 3.0, &shown);
    let intents = tap(&ctx, &mut canvas, port_of(&drawing, "b.a", true), 4.0, &shown);
    let expected = wired("x", "b.a", true, vec![("x -> b.a".to_owned(), vec![(40, low), (96, low + 16)])]);
    assert!(intents.contains(&expected), "{intents:?}");
}

/// Backspace takes the last bend away; drawn back from an input, the bends go in the order of the wire, from its value.
#[test]
fn backspace_takes_a_bend_away_and_a_wire_back_from_an_input_keeps_the_order_of_its_value() {
    let shown = on_wire();
    let (ctx, mut canvas, drawing) = wired_canvas(&shown);
    let low = below(&drawing);
    tap(&ctx, &mut canvas, port_of(&drawing, "b.a", true), 1.0, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (96, low)), 2.0, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, low)), 3.0, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (8, low + 8)), 4.0, &shown);
    canvas.take_bend_away();
    let intents = tap(&ctx, &mut canvas, port_of(&drawing, "x", false), 5.0, &shown);
    let expected = wired("x", "b.a", true, vec![("x -> b.a".to_owned(), vec![(40, low), (96, low)])]);
    assert!(intents.contains(&expected), "{intents:?}");
}

/// An input that refuses the value says why and keeps the wire; a click on a node is no bend; Escape gives the wire up,
/// and nothing is written.
#[test]
fn a_refusal_keeps_the_wire_a_node_is_no_bend_and_escape_gives_it_up() {
    let shown = on_wire();
    let (ctx, mut canvas, drawing) = wired_canvas(&shown);
    tap(&ctx, &mut canvas, port_of(&drawing, "flag", false), 1.0, &shown);
    let intents = tap(&ctx, &mut canvas, port_of(&drawing, "b.a", true), 2.0, &shown);
    assert!(matches!(intents.as_slice(), [Intent::Say(_)]), "{intents:?}");
    assert!(canvas.wiring_by_clicks());
    // The middle of the longest segment of the wire of `a`, away from every terminal.
    let wire = drawing.groups.iter().find_map(|group| group.wire.as_ref().filter(|wire| wire.value == "a")).unwrap();
    let (a, b) = wire.readers[0].1.windows(2).map(|pair| (pair[0], pair[1])).max_by_key(|(a, b)| (b.0 - a.0).abs() + (b.1 - a.1).abs()).unwrap();
    let intents = tap(&ctx, &mut canvas, Pos2::new((a.0 + b.0) as f32 / 200.0, (a.1 + b.1) as f32 / 200.0), 3.0, &shown);
    assert_eq!(intents, vec![Intent::Say("A bend goes on the empty canvas: a click on a terminal ends the wire".to_owned())]);
    assert!(canvas.wiring_by_clicks());
    frame_shown(&ctx, &mut canvas, 4.0, vec![key(egui::Key::Escape, egui::Modifiers::NONE)], &shown);
    assert!(!canvas.wiring_by_clicks());
}

/// A second click on the terminal it starts from gives the wire up; Delete gives it up too and leaves that terminal the
/// focus, so that the host empties it (decision of the owner, 2026-12-17).
#[test]
fn a_second_click_on_its_terminal_or_delete_gives_the_wire_up() {
    let shown = on_wire();
    let (ctx, mut canvas, drawing) = wired_canvas(&shown);
    let input = port_of(&drawing, "b.a", true);
    tap(&ctx, &mut canvas, input, 1.0, &shown);
    tap(&ctx, &mut canvas, input, 2.0, &shown);
    assert!(!canvas.wiring_by_clicks());
    tap(&ctx, &mut canvas, input, 3.0, &shown);
    canvas.give_up_wire();
    assert!(!canvas.wiring_by_clicks());
    assert_eq!(canvas.port_focus(), Some(("b.a".to_owned(), true)));
}

/// With the setting "click on a terminal" on `select`, a click starts no wire.
#[test]
fn on_select_a_click_on_a_terminal_starts_no_wire() {
    let shown = Shown { click_terminal: ClickTerminal::Select, ..Shown::default() };
    let (ctx, mut canvas, drawing) = wired_canvas(&shown);
    tap(&ctx, &mut canvas, port_of(&drawing, "x", false), 1.0, &shown);
    assert!(!canvas.wiring_by_clicks());
}

/// A node without `after:` has one where it would stand: a wire ended there writes it, whatever the type of its value
/// (#349).
#[test]
fn a_wire_ended_on_the_order_terminal_of_a_node_writes_its_first_after() {
    let shown = on_wire();
    let (ctx, mut canvas, drawing) = wired_canvas(&shown);
    let after = drawing.ports.iter().find(|port| port.latent && port.name == "b.after").expect("the `after:` that `b` would have");
    tap(&ctx, &mut canvas, port_of(&drawing, "flag", false), 1.0, &shown);
    let intents = tap(&ctx, &mut canvas, Pos2::new(after.x as f32, after.y as f32) / 100.0, 2.0, &shown);
    assert!(intents.contains(&wired("flag", "b.after", false, Vec::new())), "{intents:?}");
}

/// A bend in a frame that the wire does not cross is left out, and the status bar says so (decision of the owner,
/// 2026-12-17): a bend in the body of a `for`, then a click on an input outside it.
#[test]
fn a_bend_in_a_frame_that_the_wire_does_not_cross_is_left_out_and_said() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64, xs: [f64]) -> (y: [f64], z: f64) {\n    y = for v in xs {\n        s = core.add(v, 1.0)\n        collect s\n    }\n    z = core.neg(1.0)\n}\n\nlayout {\n    node y at (160, 40)\n    frame y size (320, 240)\n}\n";
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawing = drawing(text, &ViewState::default());
    canvas.set_drawing(drawing.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let shown = on_wire();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &shown);
    let looped = drawing.placed.iter().position(|placed| placed.name == "y").unwrap();
    let body = drawing.bodies.iter().position(|body| body.owner == Some(looped)).unwrap();
    let frame = drawing.bodies[body].frame;
    tap(&ctx, &mut canvas, port_of(&drawing, "x", false), 1.0, &shown);
    tap(&ctx, &mut canvas, Pos2::new(frame.2 as f32 / 100.0 - 40.0, frame.3 as f32 / 100.0 - 32.0), 2.0, &shown);
    let intents = tap(&ctx, &mut canvas, port_of(&drawing, "z.x", true), 3.0, &shown);
    assert!(intents.contains(&wired("x", "z.x", true, Vec::new())), "{intents:?}");
    assert!(intents.contains(&Intent::Tip("1 bend left out: the file cannot keep them where the wire goes".to_owned())), "{intents:?}");
}

/// A wire with a bend ended on the edge of the function (notation 2.6): made, the bend is said left out; refused, since the
/// type of its value is not known, the refusal is the last word, the only one that the status bar shows (ide.md 2).
#[test]
fn a_wire_refused_on_the_edge_says_why_and_not_the_bends_left_out() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    b = core.neg(x)\n    y = x\n}\n";
    for typed in [true, false] {
        let shown = on_wire();
        let ctx = context();
        install_fonts(&ctx);
        let mut drawn = Drawing::clone(&drawing(text, &ViewState::default()));
        let free = drawn.ports.iter().position(|port| !port.input && port.placed.is_some() && port.group.is_none()).expect("the output `b`");
        if !typed {
            drawn.ports[free].ty = None;
        }
        let start = Pos2::new(drawn.ports[free].x as f32, drawn.ports[free].y as f32) / 100.0;
        let drawing = Arc::new(drawn);
        let mut canvas = Canvas::new();
        canvas.set_drawing(drawing.clone(), false);
        // Clear of the edges of the canvas, where the view would scroll (#941).
        let clear = Vec2::splat(100.0);
        canvas.set_viewport(1.0, -clear);
        frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &shown);
        let low = on_grid(&drawing, (8, below(&drawing)));
        // Low on the right edge, clear of the terminal of `y`.
        let frame = drawing.bodies[0].frame;
        let edge = Pos2::new((frame.0 + frame.2) as f32, (frame.1 + frame.3 - 200) as f32) / 100.0;
        tap(&ctx, &mut canvas, start + clear, 1.0, &shown);
        tap(&ctx, &mut canvas, Pos2::new(low.x, start.y + 16.0) + clear, 2.0, &shown);
        let intents = tap(&ctx, &mut canvas, edge + clear, 3.0, &shown);
        let tips = intents.iter().filter(|intent| matches!(intent, Intent::Tip(_))).count();
        let refusals = intents.iter().filter(|intent| matches!(intent, Intent::Say(_))).count();
        assert_eq!((tips, refusals), if typed { (1, 0) } else { (0, 1) }, "typed: {typed}, {edge:?}, {intents:?}");
    }
}
