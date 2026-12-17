//! An open wire (notation 2.7, "An open wire"; decisions of the owner, 2026-12-17). What is expected is worked out by hand
//! from those rules: a double-click on the empty canvas, a wire started from an output, leaves it open there, its bends
//! kept but the one of the first click of the two, in units of the frame of its value; from an input it opens the list;
//! outside the frame of the value it is refused, and the wire goes on. An open wire of the file is taken up by a click on
//! its end, its `via` as bends, and wired as one step that removes it first; a drag of its end moves it; a click on its
//! line selects it, and so does a click on its end with the setting "click on a terminal" on `select`; Delete then
//! removes it.

use super::*;

/// `WIRED` with an open wire of `x`, its end at (40, 320) and one bend at (16, 320), below every node.
const LEFT_OPEN: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, flag: bool) -> (y: f64) {\n    a = core.add(x, 1.0)\n    b = core.mul(a, 2.0)\n    y = b\n}\n\nlayout {\n    wire x -> ? via (16, 320) at (40, 320)\n}\n";

/// The canvas of `text` at 100 % from the corner of the drawing, after its first frame.
fn canvas_of(text: &str, shown: &Shown) -> (egui::Context, Canvas, Arc<Drawing>) {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawing = drawing(text, &ViewState::default());
    canvas.set_drawing(drawing.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), shown);
    (ctx, canvas, drawing)
}

fn tap(ctx: &egui::Context, canvas: &mut Canvas, at: Pos2, time: f64, shown: &Shown) -> Vec<Intent> {
    click_with(ctx, canvas, at, time, egui::Modifiers::NONE, shown).1
}

/// Two clicks at `at`, close enough in time to be a double-click.
fn double(ctx: &egui::Context, canvas: &mut Canvas, at: Pos2, time: f64, shown: &Shown) -> Vec<Intent> {
    let mut intents = tap(ctx, canvas, at, time, shown);
    intents.extend(tap(ctx, canvas, at, time + 0.15, shown));
    intents
}

/// A point of the frame of the function, `(x, y)` in units from its origin, as a point of the canvas.
fn on_grid(drawing: &Drawing, (x, y): (i64, i64)) -> Pos2 {
    let origin = drawing.bodies.first().map_or((0, 0), |body| body.origin);
    Pos2::new((origin.0 + x * 100) as f32 / 100.0, (origin.1 + y * 100) as f32 / 100.0)
}

/// Below every node of the drawing, in units of the frame of the function, on its grid.
fn below(drawing: &Drawing) -> i64 {
    let origin = drawing.bodies.first().map_or(0, |body| body.origin.1);
    let bottom = drawing.placed.iter().map(|node| node.y + node.height).max().unwrap_or(0);
    ((bottom - origin) / 100 / 8 + 4) * 8
}

fn end_of_x() -> OpenEnd {
    OpenEnd { value: "x".to_owned(), at: (40, 320) }
}

/// From an output, a bend, then a double-click on the empty canvas: the wire is left open there, with the bend of the first
/// click alone, the first click of the two adding none.
#[test]
fn a_double_click_from_an_output_leaves_the_wire_open_with_its_bends() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(WIRED, &shown);
    let low = below(&drawing);
    tap(&ctx, &mut canvas, port_of(&drawing, "x", false), 1.0, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, low)), 2.0, &shown);
    let intents = double(&ctx, &mut canvas, on_grid(&drawing, (96, low + 16)) + Vec2::new(2.0, -3.0), 3.0, &shown);
    let expected = Intent::Leave(Leave { from: "x".to_owned(), within: InFrame::default(), at: (96, low + 16), via: vec![(40, low)], moved: None });
    assert_eq!(intents, vec![expected]);
    assert!(!canvas.wiring_by_clicks());
}

/// From an input, the double-click opens the list of what gives its value.
#[test]
fn a_double_click_from_an_input_opens_the_list() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(WIRED, &shown);
    let low = below(&drawing);
    tap(&ctx, &mut canvas, port_of(&drawing, "b.a", true), 1.0, &shown);
    let intents = double(&ctx, &mut canvas, on_grid(&drawing, (40, low)), 2.0, &shown);
    assert!(
        matches!(intents.as_slice(), [Intent::QuickInsert(quick)] if matches!(&**quick, Quick { source: Source::Terminal { name, .. }, leave: None, .. } if name == "b.a")),
        "{intents:?}"
    );
}

/// Outside the frame of its value, the double-click is refused, says why, and the wire goes on: a value of the body of a
/// `for`, left on the frame of the function.
#[test]
fn a_wire_is_not_left_open_outside_the_frame_of_its_value() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: [f64]) {\n    y = for v in xs {\n        s = core.add(v, 1.0)\n        collect s\n    }\n}\n\nlayout {\n    node y at (160, 40)\n    frame y size (320, 240)\n}\n";
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(text, &shown);
    let low = below(&drawing);
    tap(&ctx, &mut canvas, port_of(&drawing, "s", false), 1.0, &shown);
    let intents = double(&ctx, &mut canvas, on_grid(&drawing, (40, low)), 2.0, &shown);
    assert_eq!(intents, vec![Intent::Say("An open wire stays in the frame of its value: end it on a terminal to take it further".to_owned())]);
    assert!(canvas.wiring_by_clicks());
}

/// A click on its end takes it up again, its `via` as bends; a click on an input wires it, and removes it first, one step.
#[test]
fn a_click_on_its_end_takes_it_up_and_an_input_wires_it_with_its_bends() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, 320)), 1.0, &shown);
    assert!(canvas.wiring_by_clicks());
    let intents = tap(&ctx, &mut canvas, port_of(&drawing, "b.a", true), 2.0, &shown);
    let expected = Intent::Wire {
        from: "x".to_owned(),
        to: "b.a".to_owned(),
        arm: None,
        replace: true,
        accept_mismatch: false,
        routes: vec![("x -> b.a".to_owned(), vec![(16, 320)])],
        branch: false,
        through: Vec::new(),
        open: Some(end_of_x()),
    };
    assert!(intents.contains(&expected), "{intents:?}");
}

/// Taken up, Escape leaves it as it was; a double-click elsewhere leaves it open there, its old end removed first.
#[test]
fn taken_up_escape_leaves_it_and_a_double_click_moves_it() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, 320)), 1.0, &shown);
    let intents = frame_shown(&ctx, &mut canvas, 2.0, vec![key(egui::Key::Escape, egui::Modifiers::NONE)], &shown).2;
    assert!(!canvas.wiring_by_clicks());
    assert!(intents.iter().all(|intent| matches!(intent, Intent::Select(_))), "{intents:?}");
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, 320)), 3.0, &shown);
    let intents = double(&ctx, &mut canvas, on_grid(&drawing, (80, 336)), 4.0, &shown);
    let expected =
        Intent::Leave(Leave { from: "x".to_owned(), within: InFrame::default(), at: (80, 336), via: vec![(16, 320)], moved: Some(end_of_x()) });
    assert_eq!(intents, vec![expected]);
}

/// A drag of its end to the empty canvas moves it, its bends kept.
#[test]
fn a_drag_of_its_end_moves_it() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    let intents = drag_with(&ctx, &mut canvas, (on_grid(&drawing, (40, 320)), on_grid(&drawing, (64, 344))), 1.0, &shown);
    let expected =
        Intent::Leave(Leave { from: "x".to_owned(), within: InFrame::default(), at: (64, 344), via: vec![(16, 320)], moved: Some(end_of_x()) });
    assert!(intents.contains(&expected), "{intents:?}");
}

/// A click on its line selects it; Delete would remove it. With the setting on `select`, a click on its end selects it too,
/// and takes nothing up. Taken up, Delete removes it.
#[test]
fn a_click_on_its_line_selects_it_and_delete_removes_it() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (28, 320)), 1.0, &shown);
    assert_eq!(canvas.open_in_focus(), Some(end_of_x()));
    assert!(!canvas.wiring_by_clicks());
    // Another click elsewhere forgets it.
    tap(&ctx, &mut canvas, on_grid(&drawing, (200, 400)), 2.0, &shown);
    assert_eq!(canvas.open_in_focus(), None);
    // Taken up, Delete goes on, to remove it.
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, 320)), 3.0, &shown);
    assert!(canvas.give_up_wire());
    assert_eq!(canvas.open_in_focus(), Some(end_of_x()));

    let selects = Shown { click_terminal_selects: true, ..Shown::default() };
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &selects);
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, 320)), 1.0, &selects);
    assert!(!canvas.wiring_by_clicks());
    assert_eq!(canvas.open_in_focus(), Some(end_of_x()));
}

/// The list that a wire taken up opens says the open wire it removes, and leaves it open where the list opens.
#[test]
fn the_list_of_a_wire_taken_up_removes_it_and_can_leave_it_open() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, 320)), 1.0, &shown);
    let quick = canvas.quick_insert(&shown, false, None).expect("the list");
    assert_eq!(quick.open, Some(end_of_x()));
    assert!(quick.leave.as_ref().is_some_and(|leave| leave.moved == Some(end_of_x()) && leave.via == vec![(16, 320)]), "{quick:?}");
}

/// A drag on a segment of its line moves that segment, as for another wire, its end staying: the vertical at 16 moved
/// to 24 gives the one bend (24, 320), worked out from the route across then down of notation 2.2.
#[test]
fn a_drag_on_a_segment_of_its_line_moves_it_and_its_end_stays() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    let intents = drag_with(&ctx, &mut canvas, (on_grid(&drawing, (16, 240)), on_grid(&drawing, (24, 240))), 1.0, &shown);
    assert!(intents.contains(&Intent::RouteOpen { open: end_of_x(), via: vec![(24, 320)] }), "{intents:?}");
}

/// Another selection takes the open wire selected away: the nodes that the host then holds are what Delete removes.
#[test]
fn another_selection_takes_the_open_wire_selected_away() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (28, 320)), 1.0, &shown);
    assert_eq!(canvas.open_in_focus(), Some(end_of_x()));
    let held = Shown { selection: Selection { nodes: vec!["a".to_owned()], ..Selection::default() }, ..Shown::default() };
    frame_shown(&ctx, &mut canvas, 2.0, Vec::new(), &held);
    assert_eq!(canvas.open_in_focus(), None);
}

/// A drag of its end dropped on an input that takes it wires it, its bends kept, removing it first; dropped on a node or a wire, it
/// stays where it was, and the status bar says why; so on a wire.
#[test]
fn a_drag_of_its_end_on_an_input_wires_it_and_on_a_wire_writes_nothing() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    let intents = drag_with(&ctx, &mut canvas, (on_grid(&drawing, (40, 320)), port_of(&drawing, "b.a", true)), 1.0, &shown);
    let expected = Intent::Wire {
        from: "x".to_owned(),
        to: "b.a".to_owned(),
        arm: None,
        replace: true,
        accept_mismatch: false,
        routes: vec![("x -> b.a".to_owned(), vec![(16, 320)])],
        branch: false,
        through: Vec::new(),
        open: Some(end_of_x()),
    };
    assert!(intents.contains(&expected), "{intents:?}");
    // The middle of the longest segment of the wire of `a`, away from every terminal.
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    let wire = drawing.groups.iter().find_map(|group| group.wire.as_ref().filter(|wire| wire.value == "a")).expect("the wire of `a`");
    let (a, b) =
        wire.readers[0].1.windows(2).map(|pair| (pair[0], pair[1])).max_by_key(|(a, b)| (b.0 - a.0).abs() + (b.1 - a.1).abs()).expect("a segment");
    let on_wire = Pos2::new((a.0 + b.0) as f32 / 200.0, (a.1 + b.1) as f32 / 200.0);
    let intents = drag_with(&ctx, &mut canvas, (on_grid(&drawing, (40, 320)), on_wire), 1.0, &shown);
    assert_eq!(intents, vec![Intent::Say("An open wire ends on the empty canvas, or on a terminal that takes it".to_owned())]);
}

/// Taken up, a double-click on its own end writes nothing.
#[test]
fn a_double_click_on_its_own_end_writes_nothing() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, 320)), 1.0, &shown);
    let intents = double(&ctx, &mut canvas, on_grid(&drawing, (40, 320)), 2.0, &shown);
    assert!(intents.iter().all(|intent| !matches!(intent, Intent::Leave(_) | Intent::Wire { .. })), "{intents:?}");
    assert!(!canvas.wiring_by_clicks());
}

/// Taken up, a new drawing of the same file keeps it taken up, its bends kept.
#[test]
fn taken_up_it_goes_on_over_a_new_drawing() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawing) = canvas_of(LEFT_OPEN, &shown);
    tap(&ctx, &mut canvas, on_grid(&drawing, (40, 320)), 1.0, &shown);
    canvas.set_drawing(super::drawing(LEFT_OPEN, &ViewState::default()), false);
    let intents = tap(&ctx, &mut canvas, port_of(&drawing, "b.a", true), 2.0, &shown);
    assert!(intents.iter().any(|intent| matches!(intent, Intent::Wire { open: Some(_), .. })), "{intents:?}");
}
