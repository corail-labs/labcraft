//! At a small zoom, the body of a node takes the press, not its terminals (notation 2.6, #1100), and the `after:` that a
//! node does not have yet shows near its place alone (2.7, #1108). What is expected is read from the two issues, not from
//! the program. A `core.add` is 16 units wide: from 75 % down, its middle is within 6 points of a terminal.

use super::*;
use crate::menu::Target;

const NONE: egui::Modifiers = egui::Modifiers::NONE;

/// Two inputs of the function, then a node of two inputs and one of two, far enough from the frame.
const SUM: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, n: f64) -> (y: f64) {\n    a = core.add(x, n)\n    b = core.mul(a, n)\n    y = b\n}\n";

fn sum() -> Arc<Drawing> {
    drawing(SUM, &ViewState::default())
}

/// A canvas on `drawn` at `zoom`, its drawing at the corner.
fn at_zoom(drawn: &Arc<Drawing>, zoom: f32) -> (egui::Context, Canvas) {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(zoom, Vec2::ZERO);
    frame_with(&ctx, &mut canvas, 0.0, Vec::new());
    (ctx, canvas)
}

fn screen(canvas: &Canvas, unit: Pos2) -> Pos2 {
    canvas.rect.min + unit.to_vec2() * canvas.viewport.zoom
}

/// What a click at `at`, in units, asks for, at `zoom`, and the canvas after it.
fn clicked(drawn: &Arc<Drawing>, zoom: f32, at: Pos2) -> (Canvas, Vec<Intent>) {
    let (ctx, mut canvas) = at_zoom(drawn, zoom);
    let to = screen(&canvas, at);
    let intents = click_with(&ctx, &mut canvas, to, 1.0, NONE, &Shown::default()).1;
    (canvas, intents)
}

/// What a drag from `from` by 64 points down asks for, at `zoom`, and whether it drew a wire.
fn dragged(drawn: &Arc<Drawing>, zoom: f32, from: Pos2) -> (bool, Vec<Intent>) {
    let (ctx, mut canvas) = at_zoom(drawn, zoom);
    let from = screen(&canvas, from);
    let button = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: NONE };
    let to = from + Vec2::new(0.0, 64.0);
    frame_shown(&ctx, &mut canvas, 1.0, vec![egui::Event::PointerMoved(from), button(from, true)], &Shown::default());
    frame_shown(&ctx, &mut canvas, 1.1, vec![egui::Event::PointerMoved(to)], &Shown::default());
    let wired = canvas.wiring.is_some();
    let intents = frame_shown(&ctx, &mut canvas, 1.2, vec![egui::Event::PointerMoved(to), button(to, false)], &Shown::default()).2;
    (wired, intents)
}

/// The name of the one node the intents select.
fn selects(intents: &[Intent]) -> Option<&str> {
    intents.iter().find_map(|intent| match intent {
        Intent::Select(selection) => selection.nodes.first().map(String::as_str),
        _ => None,
    })
}

fn moves(intents: &[Intent]) -> bool {
    intents.iter().any(|intent| matches!(intent, Intent::Move { nodes, .. } if nodes.iter().any(|name| name == "a")))
}

/// A point of the body of `a` 4 units from its input `a.a`: inside, beyond the dot, within the reach of a small zoom.
fn inside(drawn: &Drawing) -> Pos2 {
    port_of(drawn, "a.a", true) + Vec2::new(4.0, 0.0)
}

/// A point just outside the body of `a`, beside its input `a.a`.
fn beside(drawn: &Drawing) -> Pos2 {
    port_of(drawn, "a.a", true) - Vec2::new(2.0, 0.0)
}

#[test]
fn at_every_zoom_the_middle_of_a_node_takes_the_node_and_beside_a_terminal_the_terminal() {
    let drawn = sum();
    let middle = centre_of(&drawn, "a");
    for zoom in [0.25, 0.55, 1.0] {
        let (canvas, intents) = clicked(&drawn, zoom, middle);
        assert_eq!((selects(&intents), canvas.port_focus), (Some("a"), None), "{zoom}: {intents:?}");
        let (wired, intents) = dragged(&drawn, zoom, middle);
        assert!(!wired && moves(&intents), "{zoom}: {intents:?}");
        let (canvas, _) = clicked(&drawn, zoom, beside(&drawn));
        assert_eq!(canvas.port_focus.map(|port| drawn.ports[port].name.as_str()), Some("a.a"), "{zoom}");
        assert!(dragged(&drawn, zoom, beside(&drawn)).0, "{zoom}: a drag beside draws a wire");
    }
}

#[test]
fn below_75_percent_a_terminal_in_the_body_is_taken_by_its_dot_alone() {
    let drawn = sum();
    let dot = port_of(&drawn, "a.a", true) + Vec2::new(1.0, 0.0);
    for zoom in [0.55, 0.74] {
        let (canvas, intents) = clicked(&drawn, zoom, inside(&drawn));
        assert_eq!((selects(&intents), canvas.port_focus), (Some("a"), None), "{zoom}: {intents:?}");
        assert!(!dragged(&drawn, zoom, inside(&drawn)).0, "{zoom}");
        let (canvas, _) = clicked(&drawn, zoom, dot);
        assert!(canvas.port_focus.is_some(), "{zoom}: on the dot");
    }
    // From 75 % up, nothing changes.
    for zoom in [0.75, 1.0] {
        let (canvas, _) = clicked(&drawn, zoom, inside(&drawn));
        assert!(canvas.port_focus.is_some(), "{zoom}");
    }
    // Below `zoom.coarse`, no dot is drawn: the whole rectangle takes the node.
    let (canvas, intents) = clicked(&drawn, 0.25, dot);
    assert_eq!((selects(&intents), canvas.port_focus), (Some("a"), None), "{intents:?}");
}

#[test]
fn a_right_click_takes_what_a_click_takes_at_a_small_zoom() {
    let drawn = sum();
    for (zoom, node) in [(0.25, true), (0.55, true), (1.0, false)] {
        let (ctx, mut canvas) = at_zoom(&drawn, zoom);
        let shown = Shown { right_click_menu: true, ..Shown::default() };
        let pos = screen(&canvas, inside(&drawn));
        let button = |pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed, modifiers: NONE };
        frame_shown(&ctx, &mut canvas, 1.0, vec![egui::Event::PointerMoved(pos), button(true)], &shown);
        frame_shown(&ctx, &mut canvas, 1.05, vec![button(false)], &shown);
        let target = canvas.menu.as_ref().map(|menu| menu.target.clone()).expect("a menu");
        assert_eq!(matches!(target, Target::Node { .. }), node, "{zoom}: {target:?}");
    }
}

/// A double-click near an input that holds nothing opens the field of its constant at 100 %, and at a small zoom the
/// function called.
#[test]
fn a_double_click_in_the_body_opens_the_function_at_a_small_zoom() {
    let main = "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    r = g(x)\n    y = r\n}\n";
    let callee = "labcraft 1\n\nfn g(a: f64, b: f64 = 1.0) -> (r: f64) {\n    r = a\n}\n";
    let drawn = drawing_of(&[("main.lcf", main), ("g.lcf", callee)], &ViewState::default());
    let at = port_of(&drawn, "r.b", true) + Vec2::new(4.5, 0.0);
    for (zoom, opens) in [(0.25, true), (0.55, true), (1.0, false)] {
        let (ctx, mut canvas) = at_zoom(&drawn, zoom);
        let to = screen(&canvas, at);
        let intents = double_click(&ctx, &mut canvas, to, 1.0);
        let opened = intents.iter().any(|intent| matches!(intent, Intent::Open { .. }));
        assert_eq!((opened, canvas.field_open()), (opens, !opens), "{zoom}: {intents:?}");
    }
}

/// A node in standard view draws a constant in its row, which a plain rectangle does not.
#[test]
fn a_plain_rectangle_takes_its_node_where_a_row_holds_a_constant() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.add(x, 1.5)\n    y = a\n}\n";
    let drawn = drawing(text, &ViewState { standard_everywhere: true, ..ViewState::default() });
    let held = drawn.ports.iter().find(|port| port.name == "a.b").and_then(|port| port.constant).map(fields::units).expect("its box");
    let placed = drawn.placed.iter().position(|placed| placed.name == "a").unwrap();
    let node = select::node_rect(&drawn, placed).unwrap();
    assert!(node.contains(held.center()), "in its row: {node:?} {held:?}");
    let (canvas, _) = clicked(&drawn, 0.55, held.center());
    assert!(canvas.port_focus.is_some(), "drawn, it takes the click");
    let (canvas, intents) = clicked(&drawn, 0.25, held.center());
    assert_eq!((selects(&intents), canvas.port_focus), (Some("a"), None), "{intents:?}");
    let (wired, intents) = dragged(&drawn, 0.25, held.center());
    assert!(!wired && moves(&intents), "{intents:?}");
}

#[test]
fn a_wire_under_way_ends_on_a_terminal_from_inside_the_body_at_every_zoom() {
    let drawn = sum();
    for zoom in [0.25, 0.55, 1.0] {
        let (ctx, mut canvas) = at_zoom(&drawn, zoom);
        let from = screen(&canvas, port_of(&drawn, "x", false));
        let to = screen(&canvas, inside(&drawn));
        let intents = drag_with(&ctx, &mut canvas, (from, to), 1.0, &Shown::default());
        assert!(intents.iter().any(|intent| matches!(intent, Intent::Wire { to, .. } if to == "a.a")), "{zoom}: {intents:?}");
    }
}

/// The chevrons painted: open lines of three points in `ink.muted`.
fn chevrons(canvas: &mut Canvas, ctx: &egui::Context, at: Pos2) -> Vec<Pos2> {
    let to = screen(canvas, at);
    let shapes = frame_shown(ctx, canvas, 2.0, vec![egui::Event::PointerMoved(to)], &Shown::default()).0;
    let muted = Theme::Light.color("ink.muted");
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Painted::Path(path) if !path.closed && path.points.len() == 3 => {
                matches!(path.stroke.color, egui::epaint::ColorMode::Solid(found) if found == muted).then(|| path.points[1])
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_order_terminal_shows_near_its_place_alone() {
    let drawn = sum();
    let order = drawn.ports.iter().find(|port| port.latent && port.name == "b.after").map(wiring::centre).expect("the `after:` of `b`");
    let middle = centre_of(&drawn, "b");
    let into = (middle - order).normalized();
    for zoom in [0.55, 1.0, 2.0] {
        let (ctx, mut canvas) = at_zoom(&drawn, zoom);
        assert!(chevrons(&mut canvas, &ctx, middle).is_empty(), "{zoom}: on the symbol");
        assert_eq!(chevrons(&mut canvas, &ctx, order + into * 4.0).len(), 1, "{zoom}: near, inside");
        assert_eq!(chevrons(&mut canvas, &ctx, order - into * 7.0).len(), 1, "{zoom}: coming to it");
        assert!(chevrons(&mut canvas, &ctx, order - into * 40.0).is_empty(), "{zoom}: far");
    }
}

#[test]
fn while_a_wire_is_drawn_the_order_terminal_shows_on_each_node_that_takes_it() {
    let drawn = sum();
    let (ctx, mut canvas) = at_zoom(&drawn, 1.0);
    let from = screen(&canvas, port_of(&drawn, "x", false));
    click_with(&ctx, &mut canvas, from, 1.0, NONE, &on_wire());
    assert!(canvas.wiring_by_clicks());
    // Both `a` and `b` can wait for `x`: neither has an `after:`.
    assert_eq!(chevrons(&mut canvas, &ctx, Pos2::new(600.0, 400.0)).len(), 2);
}

/// Below `zoom.coarse`, the bottom edge of a variadic call is inside its rectangle: a drag there moves the node.
#[test]
fn a_plain_rectangle_takes_its_node_on_the_bottom_edge_of_a_variadic_call() {
    let drawn = drawing(MERGE, &ViewState::default());
    let edge = bottom_of(&drawn, "err") - Vec2::new(0.0, 1.0);
    let values = |intents: &[Intent]| intents.iter().any(|intent| matches!(intent, Intent::Values { .. }));
    let (_, intents) = dragged(&drawn, 0.55, edge);
    assert!(values(&intents), "drawn, the edge adds values: {intents:?}");
    let (_, intents) = dragged(&drawn, 0.25, edge);
    assert!(!values(&intents) && intents.iter().any(|intent| matches!(intent, Intent::Move { .. })), "{intents:?}");
}

/// A node in a loop: its `after:` shows as the pointer comes to it over the header of the loop, and not while a structure is
/// drawn by its corners.
#[test]
fn the_order_terminal_of_a_node_in_a_loop_shows_over_the_header() {
    let text =
        "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: [f64]) {\n    y = for x in xs {\n        a = core.neg(x)\n        collect a\n    }\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let order = drawn.ports.iter().find(|port| port.latent && port.name == "a.after").map(wiring::centre).expect("the `after:` of `a`");
    let (ctx, mut canvas) = at_zoom(&drawn, 1.0);
    assert_eq!(chevrons(&mut canvas, &ctx, order - Vec2::new(0.0, 7.0)).len(), 1);
}

/// The free end of an open wire is taken as a terminal is: by its end alone in the box of a node, at a small zoom.
#[test]
fn the_end_of_an_open_wire_leaves_the_body_of_a_node_to_the_node() {
    // Where `a` stands, then an open wire of `x` that ends 4 units left of its input.
    let at = port_of(&sum(), "a.a", true);
    let (x, y) = ((at.x - 4.0) as i32, at.y as i32);
    let drawn = drawing(&format!("{SUM}\nlayout {{\n    wire x -> ? at ({x}, {y})\n}}\n"), &ViewState::default());
    let terminal = port_of(&drawn, "a.a", true);
    // Outside the body and past the reach of the terminal, the end is there to take.
    assert!(clicked(&drawn, 0.55, terminal - Vec2::new(12.0, 0.0)).0.open_focus.is_some(), "the open wire");
    for zoom in [0.25, 0.55] {
        let (canvas, intents) = clicked(&drawn, zoom, terminal + Vec2::new(4.0, 0.0));
        assert_eq!((selects(&intents), canvas.open_focus.is_none()), (Some("a"), true), "{zoom}: {intents:?}");
    }
}

/// Notation 2.6 (#1387): when two parallel wires are both within reach, a click on each selects the nearest one,
/// whichever comes first in the drawing; a click equidistant from both takes the first in the drawing.
#[test]
fn a_click_between_two_parallel_wires_within_reach_takes_the_nearest_one() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64, n: f64) -> (y: f64) {\n    y = core.add(x, n)\n}\n\nlayout {\n    node y at (160, 40)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let group_of = |wire_name: &str| {
        drawn
            .groups
            .iter()
            .enumerate()
            .find_map(|(index, group)| {
                let wire = group.wire.as_ref()?;
                wire.named.iter().any(|named| named.wire == wire_name).then_some((index, wire))
            })
            .unwrap_or_else(|| panic!("no wire {wire_name}"))
    };
    let (first_group, first_wire) = group_of("x -> y.a");
    let (second_group, second_wire) = group_of("n -> y.b");
    let first_name = if first_group < second_group { "x -> y.a" } else { "n -> y.b" };

    // Pick a horizontal segment on each wire that overlaps in x and is far enough from the terminals of `y` and the frame.
    let horizontal = |wire: &labcraft_diagram::WireOf| {
        wire.readers
            .iter()
            .flat_map(|(_, points)| points.windows(2))
            .filter_map(|pair| match pair {
                &[(ax, ay), (bx, by)] if ay == by && (bx - ax).abs() >= 2000 => Some((ax.min(bx), ax.max(bx), ay)),
                _ => None,
            })
            .max_by_key(|(left, right, _)| right - left)
            .expect("horizontal wire segment")
    };
    let (x0_a, x1_a, y_a) = horizontal(first_wire);
    let (x0_b, x1_b, y_b) = horizontal(second_wire);
    let mid_x = ((x0_a.max(x0_b) + x1_a.min(x1_b)) / 2) as f32 / 100.0;
    let ya = y_a as f32 / 100.0;
    let yb = y_b as f32 / 100.0;
    let gap = (ya - yb).abs();
    assert!(gap > 0.0, "parallel wires must be separated: {ya} vs {yb}");

    // Zoom out so reach (`5.0 / zoom`) comfortably exceeds the gap between the two parallel wires.
    let reach = gap + 4.0;
    let zoom = (5.0 / reach).min(0.4);
    assert!((5.0 / zoom).max(WIRE_REACH) > gap, "both wires must be within reach");

    let on_a = Pos2::new(mid_x, ya);
    let on_b = Pos2::new(mid_x, yb);
    let midpoint = Pos2::new(mid_x, (ya + yb) / 2.0);
    fn selected_wire(intents: &[Intent]) -> Option<&str> {
        intents.iter().find_map(|intent| match intent {
            Intent::Select(selection) => selection.wires.first().map(|w| w.wire.as_str()),
            _ => None,
        })
    }

    assert_eq!(selected_wire(&clicked(&drawn, zoom, on_a).1), Some("x -> y.a"));
    assert_eq!(selected_wire(&clicked(&drawn, zoom, on_b).1), Some("n -> y.b"));
    assert_eq!(selected_wire(&clicked(&drawn, zoom, midpoint).1), Some(first_name));

    // Also check reversed `groups` slice order: nearest still wins, and a tie still picks the first in the drawing.
    let all = |_: Option<usize>| true;
    let earlier = first_group.min(second_group);
    for order in [[first_group, second_group], [second_group, first_group]] {
        assert_eq!(select::wire_at(&drawn, &order, on_a, reach, &all), Some(first_group));
        assert_eq!(select::wire_at(&drawn, &order, on_b, reach, &all), Some(second_group));
        assert_eq!(select::wire_at(&drawn, &order, midpoint, reach, &all), Some(earlier));
    }
}
