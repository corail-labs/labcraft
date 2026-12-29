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

/// `main` with `inputs`, whose line `y = {head}` holds `first` in its arm `arm` and `last` in the other one, its frame enlarged so that the
/// arm has room for a bend below its node.
fn two_arms(inputs: &str, head: &str, (arm, first): (&str, &str), last: &str) -> String {
    format!(
        "labcraft 1\n\nuse core\n\nfn main({inputs}) -> (y: f64) {{\n    y = {head} {{\n        {arm} => {{\n            a = {first}\n            yield a\n        }}\n        {last}\n    }}\n}}\n\nlayout {{\n    node y at (160, 40)\n    frame y size (320, 240)\n}}\n"
    )
}

/// `level` is yielded by the arm `_` as it is, and read by the node of the arm `0`.
fn shared_yield() -> String {
    two_arms("mode: i32, level: f64, gain: f64", "match mode", ("0", "core.mul(level, gain)"), "_ => yield level")
}

/// What the clicks on these points of the canvas ask for, `text` shown at 100 % from its corner.
fn asked_by(text: &str, clicks: impl Fn(&Drawing) -> Vec<Pos2>) -> Vec<Intent> {
    asked_in(text, &ViewState::default(), clicks)
}

/// As [`asked_by`], drawn in `view`.
fn asked_in(text: &str, view: &ViewState, clicks: impl Fn(&Drawing) -> Vec<Pos2>) -> Vec<Intent> {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawing = drawing(text, view);
    canvas.set_drawing(drawing.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let shown = on_wire();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &shown);
    let points = clicks(&drawing);
    points.into_iter().enumerate().flat_map(|(rank, at)| tap(&ctx, &mut canvas, at, 1.0 + rank as f64, &shown)).collect()
}

/// The terminal of the frame of the function that gives `name`.
fn given(drawing: &Drawing, name: &str) -> Pos2 {
    let port = drawing.ports.iter().find(|port| port.name == name && !port.input && !port.notch && port.body == 0).unwrap();
    wiring::centre(port)
}

/// The `yield` of the arm `arm`, by its index.
fn yield_of(drawing: &Drawing, arm: &str) -> usize {
    drawing.ports.iter().position(|port| port.input && port.frame && port.arm == arm).unwrap_or_else(|| panic!("no `yield` of `{arm}`"))
}

/// Below the node and the wires of the body of the terminal `port`, in units of its frame, and on the canvas.
fn low_in_the_frame_of(drawing: &Drawing, port: usize) -> ((i64, i64), Pos2) {
    let body = &drawing.bodies[drawing.ports[port].body];
    let on_grid = |value: i64, origin: i64| (value - origin) / 800 * 8;
    let (x, y) = (on_grid(body.frame.0 + 4_000, body.origin.0), on_grid(body.frame.1 + body.frame.3 - 1_600, body.origin.1));
    ((x, y), Pos2::new((body.origin.0 + x * 100) as f32, (body.origin.1 + y * 100) as f32) / 100.0)
}

fn into_the_arm(from: &str, arm: &str, routes: Vec<(String, Vec<(i64, i64)>)>) -> Intent {
    let Intent::Wire { from, to, replace, accept_mismatch, routes, branch, through, open, .. } = wired(from, "y", true, routes) else {
        panic!("{from}")
    };
    Intent::Wire { from, to, arm: Some(arm.to_owned()), replace, accept_mismatch, routes, branch, through, open }
}

fn left_out(intents: &[Intent]) -> Vec<&str> {
    intents.iter().filter_map(|intent| if let Intent::Tip(said) = intent { Some(said.as_str()) } else { None }).collect()
}

/// A bend in an arm, of a value that another arm yields as it is: `layout` keeps the automatic route of that `yield` (spec 11), so the wire
/// is written without it, drawn from the value or back from the output, in a `match`, a `handle` and an `events`. A value that no other arm
/// yields keeps its bend.
#[test]
fn a_bend_to_a_yield_whose_value_another_arm_yields_is_left_out_and_said() {
    let handle = two_arms("e: error, level: f64, gain: f64", "handle e", ("ok", "core.mul(level, gain)"), "_ => yield level");
    let events = two_arms("quit: notifier<bool>, level: f64, gain: f64", "events", ("quit", "core.mul(level, gain)"), "timeout 1 s => yield level");
    for (text, arm) in [(shared_yield(), "0"), (handle, "ok"), (events, "quit")] {
        for back in [false, true] {
            for (value, kept) in [("level", false), ("gain", true)] {
                let drawn = drawing(&text, &ViewState::default());
                let (via, _) = low_in_the_frame_of(&drawn, yield_of(&drawn, arm));
                let intents = asked_by(&text, |drawing| {
                    let end = yield_of(drawing, arm);
                    let mut clicks = vec![given(drawing, value), low_in_the_frame_of(drawing, end).1, wiring::centre(&drawing.ports[end])];
                    if back {
                        clicks.reverse();
                    }
                    clicks
                });
                let routes = if kept { vec![(format!("{value} -> y"), vec![via])] } else { Vec::new() };
                assert!(intents.contains(&into_the_arm(value, arm, routes)), "{value}, back: {back}, {intents:?}\n{text}");
                let said = if kept { Vec::new() } else { vec!["1 bend left out: the file cannot keep them where the wire goes"] };
                assert_eq!(left_out(&intents), said, "{value}, back: {back}\n{text}");
            }
        }
    }
}

/// The bend outside of the structure is kept, the wire named by the input where the value crosses its edge, `level -> y.level` (spec 11):
/// `level -> y` is the wire of a `yield`, that of another arm or the one made. A value that is also the selector enters by it, the input 0,
/// which `wire.route` does not write yet, so that bend is left out too.
#[test]
fn a_bend_outside_of_a_structure_is_kept_beside_a_yield_of_the_same_value() {
    let selector = two_arms("level: bool", "match level", ("true", "core.not(level)"), "false => yield level").replace("(y: f64)", "(y: bool)");
    let [one, both] = ["1 bend", "2 bends"].map(|bends| format!("{bends} left out: the file cannot keep them where the wire goes"));
    for (text, arm, value, names, said) in [
        (shared_yield(), "0", "level", &["level -> y.level"][..], vec![one.as_str()]),
        (shared_yield(), "0", "gain", &["gain -> y.gain", "gain -> y"][..], Vec::new()),
        (selector, "true", "level", &[][..], vec![both.as_str()]),
    ] {
        let drawn = drawing(&text, &ViewState::default());
        let (low, (via, _)) = (below(&drawn), low_in_the_frame_of(&drawn, yield_of(&drawn, arm)));
        let intents = asked_by(&text, |drawing| {
            let end = yield_of(drawing, arm);
            vec![given(drawing, value), on_grid(drawing, (40, low)), low_in_the_frame_of(drawing, end).1, wiring::centre(&drawing.ports[end])]
        });
        let routes = names.iter().zip([(40, low), via]).map(|(name, bend)| ((*name).to_owned(), vec![bend])).collect();
        assert!(intents.contains(&into_the_arm(value, arm, routes)), "{intents:?}\n{text}");
        assert_eq!(left_out(&intents), said, "{intents:?}\n{text}");
    }
}

/// A wire to an output of the function takes the name of the output from the node that gave it, so a wire that ends at that node, inside of
/// it (`last c`) or at its edge, has another name once the new one is written, and the bend is kept.
#[test]
fn a_bend_to_an_output_is_kept_beside_the_wires_of_the_node_that_gave_it() {
    for lines in ["last c", "n = core.not(c)\n        last n"] {
        let text =
            format!("labcraft 1\n\nuse core\n\nfn main(xs: [f64], c: bool) -> (y: bool) {{\n    y = for v in xs {{\n        {lines}\n    }}\n}}\n");
        let low = below(&drawing(&text, &ViewState::default()));
        let intents = asked_by(&text, |drawing| vec![given(drawing, "c"), on_grid(drawing, (40, low)), port_of(drawing, "output y", true)]);
        assert!(intents.contains(&wired("c", "output y", true, vec![("c -> y".to_owned(), vec![(40, low)])])), "{intents:?}\n{text}");
        assert_eq!(left_out(&intents), Vec::<&str>::new(), "{text}");
    }
}

/// The wire of a `yield` drawn again replaces the one of its name, in tabs too, where the arms share the terminal of the structure.
#[test]
fn a_bend_of_a_yield_drawn_again_is_kept_with_the_arms_in_tabs() {
    let text = two_arms("e: error, n1: f64, c: f64", "handle e", ("ok", "core.mul(n1, c)"), "_ => yield c").replacen("yield a\n", "yield n1\n", 1);
    for tabs in [false, true] {
        let view = ViewState { tabs, ..ViewState::default() };
        let drawn = drawing(&text, &view);
        let (via, _) = low_in_the_frame_of(&drawn, yield_of(&drawn, "ok"));
        let intents = asked_in(&text, &view, |drawing| {
            let end = yield_of(drawing, "ok");
            vec![given(drawing, "n1"), low_in_the_frame_of(drawing, end).1, wiring::centre(&drawing.ports[end])]
        });
        assert!(intents.contains(&into_the_arm("n1", "ok", vec![("n1 -> y".to_owned(), vec![via])])), "tabs: {tabs}, {intents:?}");
        assert_eq!(left_out(&intents), Vec::<&str>::new(), "tabs: {tabs}");
    }
}

/// Read inside by a second name too (`n = g`), the value enters the structure by two wires of one name outside, `g -> y.g`, which no command
/// tells apart: the wire is written without the bend outside. Once the new wire takes the one reader of `n`, a single wire enters.
#[test]
fn a_bend_outside_of_a_structure_that_reads_a_second_name_of_the_value_is_left_out() {
    let said = "1 bend left out: the file cannot keep them where the wire goes";
    for (first, second, names, tips) in [("g", "n", &[][..], &[said][..]), ("n", "g", &["g -> y.g"][..], &[][..])] {
        let text = format!(
            "labcraft 1\n\nuse core\n\nfn main(g: f64, mode: i32) -> (y: f64) {{\n    n = g\n    y = match mode {{\n        0 => {{\n            a = core.mul(2.0, {first})\n            yield a\n        }}\n        _ => {{\n            b = core.add(2.0, {second})\n            yield g\n        }}\n    }}\n}}\n"
        );
        let low = below(&drawing(&text, &ViewState::default()));
        let intents = asked_by(&text, |drawing| vec![given(drawing, "g"), on_grid(drawing, (40, low)), port_of(drawing, "a.b", true)]);
        let routes = names.iter().map(|name| ((*name).to_owned(), vec![(40, low)])).collect();
        assert!(intents.contains(&wired("g", "a.b", true, routes)), "{intents:?}\n{text}");
        assert_eq!(left_out(&intents), tips, "{text}");
    }
}

/// A carry that starts from the value makes two wires of it to the loop, so the bend outside names the input of the one drawn.
#[test]
fn a_bend_outside_of_a_loop_is_kept_beside_a_carry_of_the_same_value() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64], g: f64) -> (y: f64) {\n    y = for v in xs, carry k = g {\n        s = core.mul(v, 2.0)\n        n = core.add(k, s)\n        next k = n\n        last s\n    }\n}\n\nlayout {\n    node y at (160, 40)\n    frame y size (320, 240)\n}\n";
    let low = below(&drawing(text, &ViewState::default()));
    let intents = asked_by(text, |drawing| vec![given(drawing, "g"), on_grid(drawing, (40, low)), port_of(drawing, "s.b", true)]);
    assert!(intents.contains(&wired("g", "s.b", true, vec![("g -> y.g".to_owned(), vec![(40, low)])])), "{intents:?}");
}

/// A branch writes its junction by the name of its wire (notation 2.4), so one of `a` writes none when another arm yields an `a` of its own.
#[test]
fn a_branch_to_a_yield_named_as_that_of_another_arm_leaves_its_junction_to_the_drawing() {
    let own = "_ => {\n            a = core.neg(level)\n            yield a\n        }";
    for (last, routes) in [(own, 0), ("_ => yield level", 1)] {
        let text = two_arms("mode: i32, level: f64, gain: f64", "match mode", ("0", "core.mul(level, gain)"), last);
        let text = text.replacen("yield a\n", "b = core.neg(a)\n            yield b\n", 1);
        let drawing = drawing(&text, &ViewState::default());
        let end = yield_of(&drawing, "0");
        let body = drawing.ports[end].body;
        let mut wires = drawing.groups.iter().map(|group| group.wire.as_ref());
        let group = wires.position(|wire| wire.is_some_and(|wire| wire.value == "a" && wire.body == body)).unwrap();
        let start = drawing.groups[group].wire.as_ref().unwrap().readers[0].1[0];
        let wiring = wiring::Wiring::branch(&drawing, group, Pos2::new(start.0 as f32 / 100.0 + 8.0, start.1 as f32 / 100.0), 4.0).unwrap();
        let Some(Intent::Wire { routes: written, .. }) = wiring.intent(&drawing, end, true, false, Vec::new()) else { panic!("{text}") };
        assert_eq!(written.len(), routes, "{written:?}\n{text}");
    }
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
