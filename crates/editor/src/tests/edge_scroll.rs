//! The view that scrolls while a gesture holds the pointer near an edge of the canvas (notation 2.6, "Scrolling at an edge";
//! #941). The expected values are worked out by hand from the rule: from nothing at 32 points from the edge to 1,200 points
//! a second at the edge. The canvas is 1340 × 560 points, at 400 %: it shows 335 × 140 units. At 8 points from an edge the
//! speed is 1200 × 24 / 32 = 900 points a second, 225 units.

use super::*;
use crate::edge_scroll::{FASTEST, speed, within};
use scrolling::{LONG, button};

/// In the middle of the canvas, at 8 points from its right edge.
const RIGHT: Pos2 = Pos2::new(1332.0, 200.0);
/// The view that most tests start from: its middle at (227.5, 60), over the drawing, 470 × 116 units.
const VIEW: Vec2 = Vec2::new(60.0, -10.0);

/// [`LONG`] at 400 %, the corner of the view at `origin`.
fn canvas_at(origin: Vec2, shown: &Shown) -> (egui::Context, Canvas, Arc<Drawing>) {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(LONG, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(4.0, origin);
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), shown);
    (ctx, canvas, drawn)
}

fn near(found: Vec2, expected: Vec2) {
    assert!((found - expected).length() < 0.01, "{found:?}, expected {expected:?}");
}

/// A press at `from`, then the pointer at `by_way`, then at `to`, at 0.2, 0.3 and 0.4 s: the gesture is under way, and the
/// time near an edge counts from 0.4 s.
fn drag_to(ctx: &egui::Context, canvas: &mut Canvas, (from, by_way, to): (Pos2, Pos2, Pos2), shown: &Shown) -> Vec<Intent> {
    let steps =
        [vec![egui::Event::PointerMoved(from), button(from, true)], vec![egui::Event::PointerMoved(by_way)], vec![egui::Event::PointerMoved(to)]];
    let mut intents = Vec::new();
    for (at, events) in steps.into_iter().enumerate() {
        intents.extend(frame_shown(ctx, canvas, 0.2 + at as f64 * 0.1, events, shown).2);
    }
    intents
}

/// `count` frames with no event, up to `seconds` after `from`: the pointer is still.
fn hold(ctx: &egui::Context, canvas: &mut Canvas, (from, seconds): (f64, f64), count: u32, shown: &Shown) {
    for at in 1..=count {
        frame_shown(ctx, canvas, from + seconds * f64::from(at) / f64::from(count), Vec::new(), shown);
    }
}

/// A point of the canvas over nothing, inside the frame of the function: where a rectangle starts.
const EMPTY: Pos2 = Pos2::new(205.0, 40.0);

#[test]
fn the_speed_grows_toward_the_edge_and_an_edge_not_left_yet_gives_none() {
    let rect = Rect::from_min_size(Pos2::new(100.0, 50.0), Vec2::new(400.0, 300.0));
    let all = [true; 4];
    let at = |x: f32, y: f32| speed(rect, Pos2::new(x, y), all);
    assert_eq!(at(300.0, 200.0), Vec2::ZERO);
    assert_eq!(at(132.0, 200.0), Vec2::ZERO, "at 32 points, not yet");
    assert_eq!(at(116.0, 200.0), Vec2::new(-600.0, 0.0), "halfway, half the speed");
    assert_eq!(at(492.0, 200.0), Vec2::new(900.0, 0.0));
    assert_eq!(at(300.0, 58.0), Vec2::new(0.0, -900.0));
    assert_eq!(at(300.0, 350.0), Vec2::new(0.0, FASTEST));
    assert_eq!(at(900.0, 200.0), Vec2::new(FASTEST, 0.0), "past the edge, no faster than at it");
    assert_eq!(at(492.0, 334.0), Vec2::new(900.0, 600.0), "both ways in a corner");
    // The right edge alone was not left: the bottom one scrolls.
    assert_eq!(speed(rect, Pos2::new(492.0, 334.0), [true, true, false, true]), Vec2::new(0.0, 600.0));
}

#[test]
fn the_middle_of_the_view_stays_over_the_drawing_and_a_view_past_it_is_not_brought_back() {
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(470.0, 116.0));
    let by = Vec2::new(50.0, -50.0);
    assert_eq!(within(bounds, Pos2::new(200.0, 60.0), by), by);
    assert_eq!(within(bounds, Pos2::new(450.0, 20.0), by), Vec2::new(20.0, -20.0));
    assert_eq!(within(bounds, Pos2::new(600.0, -30.0), by), Vec2::ZERO);
    assert_eq!(within(bounds, Pos2::new(600.0, -30.0), -by), -by, "back toward the drawing, it goes");
}

#[test]
fn a_rectangle_held_near_an_edge_or_a_corner_scrolls_that_way_until_the_pointer_leaves_it() {
    let shown = Shown::default();
    // A tenth of a second at 225 units a second: 22.5 units.
    for (to, by) in [
        (Pos2::new(8.0, 200.0), Vec2::new(-22.5, 0.0)),
        (Pos2::new(600.0, 8.0), Vec2::new(0.0, -22.5)),
        (RIGHT, Vec2::new(22.5, 0.0)),
        (Pos2::new(600.0, 552.0), Vec2::new(0.0, 22.5)),
        (Pos2::new(1332.0, 552.0), Vec2::new(22.5, 22.5)),
        // Past the canvas, the speed of the edge: 1200 points a second, 300 units.
        (Pos2::new(1500.0, 200.0), Vec2::new(30.0, 0.0)),
    ] {
        let (ctx, mut canvas, _) = canvas_at(VIEW, &shown);
        let from = canvas.screen_of(EMPTY);
        drag_to(&ctx, &mut canvas, (from, from + Vec2::new(40.0, 20.0), to), &shown);
        near(canvas.viewport().1, VIEW);
        hold(&ctx, &mut canvas, (0.4, 0.1), 2, &shown);
        near(canvas.viewport().1, VIEW + by);
        // Away from the edge, it stops at once.
        frame_shown(&ctx, &mut canvas, 0.6, vec![egui::Event::PointerMoved(from)], &shown);
        hold(&ctx, &mut canvas, (0.6, 0.2), 2, &shown);
        near(canvas.viewport().1, VIEW + by);
    }
}

#[test]
fn the_distance_goes_by_the_time_and_not_by_the_frames_and_a_long_frame_does_not_jump() {
    let shown = Shown::default();
    // 0.6 s at 225 units a second: 135 units.
    for frames in [10, 60] {
        let (ctx, mut canvas, _) = canvas_at(VIEW, &shown);
        let from = canvas.screen_of(EMPTY);
        drag_to(&ctx, &mut canvas, (from, from + Vec2::new(40.0, 20.0), RIGHT), &shown);
        hold(&ctx, &mut canvas, (0.4, 0.6), frames, &shown);
        near(canvas.viewport().1, VIEW + Vec2::new(135.0, 0.0));
    }
    // One frame of two seconds counts a tenth of one.
    let (ctx, mut canvas, _) = canvas_at(VIEW, &shown);
    let from = canvas.screen_of(EMPTY);
    drag_to(&ctx, &mut canvas, (from, from + Vec2::new(40.0, 20.0), RIGHT), &shown);
    hold(&ctx, &mut canvas, (0.4, 2.0), 1, &shown);
    near(canvas.viewport().1, VIEW + Vec2::new(22.5, 0.0));
}

#[test]
fn a_pointer_left_at_the_edge_takes_the_view_no_further_than_the_drawing_at_its_middle_and_asks_for_no_more_frames() {
    // By clicks: a drag of a rectangle paints each frame anyway.
    let shown = on_wire();
    let (ctx, mut canvas) = wire_by_clicks(&shown);
    let mut delay = |time: f64| {
        let output = ctx.run_ui(input(time), |ui| {
            canvas.show(ui, Theme::Light, &shown);
        });
        let delay = output.viewport_output.get(&egui::ViewportId::ROOT).map(|viewport| viewport.repaint_delay);
        output.drop_without_applying_deltas();
        (delay, canvas.viewport().1)
    };
    assert_eq!(delay(2.05).0, Some(std::time::Duration::ZERO), "it scrolls: the next frame at once");
    // 242.5 units to go, at 225 a second: there in less than 2 s. The right edge of the drawing, 470, is then at the middle
    // of the view, 167.5 units from its corner.
    let mut last = None;
    for at in 1..=40 {
        last = Some(delay(2.05 + f64::from(at) * 0.05));
    }
    let (last, origin) = last.unwrap();
    near(origin, Vec2::new(302.5, -10.0));
    assert_ne!(last, Some(std::time::Duration::ZERO));
}

#[test]
fn a_rectangle_that_scrolled_selects_all_it_covers() {
    let shown = Shown::default();
    let (ctx, mut canvas, _) = canvas_at(VIEW, &shown);
    let from = canvas.screen_of(EMPTY);
    // Down to 90 units, (90 + 10) × 4 = 400 points: past the nodes, which are from 64 to 80.
    let to = Pos2::new(1332.0, 400.0);
    let mut intents = drag_to(&ctx, &mut canvas, (from, from + Vec2::new(40.0, 20.0), to), &shown);
    hold(&ctx, &mut canvas, (0.4, 0.1), 2, &shown);
    intents.extend(frame_shown(&ctx, &mut canvas, 0.6, vec![button(to, false)], &shown).2);
    // From 205 to 60 + 22.5 + 333 = 415.5: `d` ends at 203, and `y` goes from 387 to 403.
    assert_eq!(intents, vec![selecting(&["e", "f", "g", "h", "y"], &[], &[])]);
    near(canvas.viewport().1, VIEW + Vec2::new(22.5, 0.0));
}

#[test]
fn a_node_dragged_to_the_edge_goes_as_far_as_the_pointer_and_the_view_together() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawn) = canvas_at(VIEW, &shown);
    let from = canvas.screen_of(centre_of(&drawn, "d"));
    let to = Pos2::new(1332.0, from.y);
    let mut intents = drag_to(&ctx, &mut canvas, (from, from + Vec2::new(40.0, 0.0), to), &shown);
    hold(&ctx, &mut canvas, (0.4, 0.1), 2, &shown);
    intents.extend(frame_shown(&ctx, &mut canvas, 0.6, vec![button(to, false)], &shown).2);
    // From 195 units, at (195 - 60) × 4 = 540 points: 792 points, 198 units, and the 22.5 of the view: 220.5, 224 on the grid.
    assert_eq!(from.x, 540.0);
    assert_eq!(intents, vec![selecting(&["d"], &[], &[]), moving_of(&["d"], (224, 0))]);
}

#[test]
fn a_wire_dragged_to_a_terminal_out_of_the_view_ends_on_it_and_writes_nothing_else() {
    let shown = Shown::default();
    let start = Vec2::new(0.0, -10.0);
    let (ctx, mut canvas, drawn) = canvas_at(start, &shown);
    let target = port_of(&drawn, "y.x", true);
    assert!(target.x > 335.0, "out of the view at the start");
    let from = canvas.screen_of(port_of(&drawn, "b", false));
    let mut intents = drag_to(&ctx, &mut canvas, (from, from + Vec2::new(100.0, 60.0), RIGHT), &shown);
    hold(&ctx, &mut canvas, (0.4, 0.4), 8, &shown);
    near(canvas.viewport().1, start + Vec2::new(90.0, 0.0));
    let to = canvas.screen_of(target);
    intents.extend(frame_shown(&ctx, &mut canvas, 0.9, vec![egui::Event::PointerMoved(to)], &shown).2);
    intents.extend(frame_shown(&ctx, &mut canvas, 1.0, vec![button(to, false)], &shown).2);
    assert_eq!(intents, vec![wiring_of("b", "y.x", true)]);
}

/// A wire by clicks from `c`, with a bend at [`EMPTY`], the pointer then at [`RIGHT`], at 2 s.
fn wire_by_clicks(shown: &Shown) -> (egui::Context, Canvas) {
    let (ctx, mut canvas, drawn) = canvas_at(VIEW, shown);
    let from = canvas.screen_of(port_of(&drawn, "c", false));
    click_with(&ctx, &mut canvas, from, 1.0, egui::Modifiers::NONE, shown);
    let bend = canvas.screen_of(EMPTY);
    click_with(&ctx, &mut canvas, bend, 1.5, egui::Modifiers::NONE, shown);
    frame_shown(&ctx, &mut canvas, 2.0, vec![egui::Event::PointerMoved(RIGHT)], shown);
    assert_eq!(canvas.wiring.as_ref().map(|wiring| wiring.bends.len()), Some(1));
    (ctx, canvas)
}

#[test]
fn a_wire_by_clicks_keeps_its_end_under_a_still_pointer_and_its_bend_in_its_place() {
    let shown = on_wire();
    let (ctx, mut canvas) = wire_by_clicks(&shown);
    let bend = canvas.wiring.as_ref().unwrap().bends[0];
    hold(&ctx, &mut canvas, (2.0, 0.1), 2, &shown);
    near(canvas.viewport().1, VIEW + Vec2::new(22.5, 0.0));
    let wiring = canvas.wiring.as_ref().unwrap();
    // The pointer: 1332 / 4 = 333 units from the corner of the view, 200 / 4 = 50 down.
    near(wiring.at.to_vec2(), Vec2::new(60.0 + 22.5 + 333.0, 40.0));
    assert_eq!(wiring.bends, vec![bend]);
    // The pointer gone from the canvas, to a menu or to another window: nothing scrolls.
    frame_shown(&ctx, &mut canvas, 2.2, vec![egui::Event::PointerGone], &shown);
    hold(&ctx, &mut canvas, (2.2, 0.2), 2, &shown);
    near(canvas.viewport().1, VIEW + Vec2::new(22.5, 0.0));
}

#[test]
fn over_a_scroll_bar_a_wire_by_clicks_scrolls_too_and_its_end_follows() {
    let shown = on_wire();
    let (ctx, mut canvas) = wire_by_clicks(&shown);
    // The vertical bar is from 2 to 10 points from the edge. At 4 points: 1200 × 28 / 32 = 1050 points a second, 262.5 units.
    frame_shown(&ctx, &mut canvas, 2.05, vec![egui::Event::PointerMoved(Pos2::new(1336.0, 200.0))], &shown);
    let before = canvas.viewport().1;
    hold(&ctx, &mut canvas, (2.05, 0.1), 2, &shown);
    let origin = canvas.viewport().1;
    near(origin - before, Vec2::new(26.25, 0.0));
    near(canvas.wiring.as_ref().unwrap().at.to_vec2(), origin + Vec2::new(334.0, 50.0));
}

/// The view moved by the wheel, then by a zoom around the middle of the canvas, as a button asks for it (notation 2.7, "A
/// wire by clicks"; #1218).
#[test]
fn a_view_that_moves_under_a_still_pointer_keeps_the_end_of_a_wire_by_clicks_there() {
    let shown = on_wire();
    let (ctx, mut canvas) = wire_by_clicks(&shown);
    let bend = canvas.wiring.as_ref().unwrap().bends[0];
    // Away from the edges.
    let still = Pos2::new(600.0, 200.0);
    frame_shown(&ctx, &mut canvas, 2.05, vec![egui::Event::PointerMoved(still)], &shown);
    frame_shown(&ctx, &mut canvas, 2.1, vec![wheel(Vec2::new(-40.0, 80.0))], &shown);
    hold(&ctx, &mut canvas, (2.1, 1.0), 50, &shown);
    let (_, origin) = canvas.viewport();
    // 40 points to the right and 80 up, at 400 %.
    near(origin, VIEW + Vec2::new(10.0, -20.0));
    let wiring = canvas.wiring.as_ref().unwrap();
    near(wiring.at.to_vec2(), origin + Vec2::new(150.0, 50.0));
    assert_eq!(wiring.bends, vec![bend]);

    canvas.zoom_to(2.0);
    hold(&ctx, &mut canvas, (3.2, 0.1), 2, &shown);
    let (zoom, zoomed) = canvas.viewport();
    assert_eq!(zoom, 2.0);
    assert_ne!(zoomed, origin);
    near(canvas.wiring.as_ref().unwrap().at.to_vec2(), zoomed + Vec2::new(300.0, 100.0));
}

#[test]
fn after_tab_the_wheel_does_not_give_a_wire_back_to_the_pointer() {
    let shown = on_wire();
    let (ctx, mut canvas) = wire_by_clicks(&shown);
    frame_shown(&ctx, &mut canvas, 2.05, vec![egui::Event::PointerMoved(Pos2::new(600.0, 200.0))], &shown);
    frame_shown(&ctx, &mut canvas, 2.1, vec![key(egui::Key::Tab, egui::Modifiers::NONE)], &shown);
    let (origin, wiring) = (canvas.viewport().1, canvas.wiring.as_ref().unwrap());
    let (at, over) = (wiring.at, wiring.over);
    assert!(over.is_some(), "Tab goes to a terminal that takes the wire");
    frame_shown(&ctx, &mut canvas, 2.2, vec![wheel(Vec2::new(0.0, 80.0))], &shown);
    hold(&ctx, &mut canvas, (2.2, 1.0), 50, &shown);
    near(canvas.viewport().1, origin + Vec2::new(0.0, -20.0));
    let wiring = canvas.wiring.as_ref().unwrap();
    assert_eq!((wiring.at, wiring.over), (at, over));
}

#[test]
fn after_tab_a_pointer_left_at_the_edge_neither_scrolls_nor_takes_the_wire_back() {
    let shown = on_wire();
    let (ctx, mut canvas) = wire_by_clicks(&shown);
    frame_shown(&ctx, &mut canvas, 2.0, vec![key(egui::Key::Tab, egui::Modifiers::NONE)], &shown);
    let (origin, wiring) = (canvas.viewport().1, canvas.wiring.as_ref().unwrap());
    let (at, over) = (wiring.at, wiring.over);
    assert!(over.is_some(), "Tab goes to a terminal that takes the wire");
    hold(&ctx, &mut canvas, (2.0, 0.5), 5, &shown);
    let wiring = canvas.wiring.as_ref().unwrap();
    assert_eq!((canvas.viewport().1, wiring.at, wiring.over), (origin, at, over));
    // The pointer moves: it leads again, and scrolls.
    frame_shown(&ctx, &mut canvas, 2.6, vec![egui::Event::PointerMoved(RIGHT + Vec2::new(0.0, 4.0))], &shown);
    hold(&ctx, &mut canvas, (2.6, 0.1), 2, &shown);
    near(canvas.viewport().1, origin + Vec2::new(22.5, 0.0));
}

#[test]
fn a_wire_started_with_the_keys_scrolls_nothing_until_the_pointer_moves() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawn) = canvas_at(VIEW, &shown);
    // The pointer through the middle, then left at the edge; the canvas has the keyboard and a terminal the focus.
    let from = canvas.screen_of(port_of(&drawn, "c", false));
    click_with(&ctx, &mut canvas, from, 1.0, egui::Modifiers::NONE, &shown);
    frame_shown(&ctx, &mut canvas, 1.5, vec![egui::Event::PointerMoved(RIGHT)], &shown);
    canvas.wiring = Wiring::new(&drawn, canvas.port_focus.unwrap(), port_of(&drawn, "c", false), wiring::State::Clicks);
    hold(&ctx, &mut canvas, (1.5, 0.5), 5, &shown);
    assert_eq!((canvas.viewport().1, canvas.wiring.as_ref().map(|wiring| wiring.at)), (VIEW, Some(port_of(&drawn, "c", false))));
}

#[test]
fn a_wire_from_a_terminal_near_an_edge_scrolls_there_only_once_the_pointer_left_it() {
    let shown = Shown::default();
    let drawn = drawing(LONG, &ViewState::default());
    // The output of `f` at 8 points from the right edge: 333 units from the corner of the view.
    let start = Vec2::new(port_of(&drawn, "f", false).x - 333.0, -10.0);
    let (ctx, mut canvas, _) = canvas_at(start, &shown);
    let from = canvas.screen_of(port_of(&drawn, "f", false));
    // Along the edge, never 32 points from it.
    drag_to(&ctx, &mut canvas, (from, from - Vec2::new(0.0, 60.0), RIGHT), &shown);
    hold(&ctx, &mut canvas, (0.4, 0.4), 4, &shown);
    near(canvas.viewport().1, start);
    // The bottom edge was never near: it scrolls, and the right one still does not.
    frame_shown(&ctx, &mut canvas, 0.9, vec![egui::Event::PointerMoved(Pos2::new(1332.0, 552.0))], &shown);
    hold(&ctx, &mut canvas, (0.9, 0.1), 2, &shown);
    near(canvas.viewport().1, start + Vec2::new(0.0, 22.5));
    // Out of it and back.
    frame_shown(&ctx, &mut canvas, 1.1, vec![egui::Event::PointerMoved(Pos2::new(1200.0, 200.0))], &shown);
    frame_shown(&ctx, &mut canvas, 1.2, vec![egui::Event::PointerMoved(RIGHT)], &shown);
    hold(&ctx, &mut canvas, (1.2, 0.1), 2, &shown);
    near(canvas.viewport().1, start + Vec2::new(22.5, 22.5));
}

#[test]
fn escape_while_the_view_scrolls_stops_the_gesture_and_leaves_the_view_there() {
    let shown = Shown::default();
    let (ctx, mut canvas, drawn) = canvas_at(VIEW, &shown);
    let from = canvas.screen_of(port_of(&drawn, "c", false));
    let mut intents = drag_to(&ctx, &mut canvas, (from, from + Vec2::new(100.0, 60.0), RIGHT), &shown);
    hold(&ctx, &mut canvas, (0.4, 0.1), 2, &shown);
    intents.extend(frame_shown(&ctx, &mut canvas, 0.5, vec![key(egui::Key::Escape, egui::Modifiers::NONE)], &shown).2);
    hold(&ctx, &mut canvas, (0.5, 0.5), 5, &shown);
    near(canvas.viewport().1, VIEW + Vec2::new(22.5, 0.0));
    intents.extend(frame_shown(&ctx, &mut canvas, 1.1, vec![button(RIGHT, false)], &shown).2);
    assert_eq!(intents, Vec::new());
}

#[test]
fn a_drag_that_gives_up_a_wire_by_clicks_does_not_take_its_edges() {
    let shown = on_wire();
    let drawn = drawing(LONG, &ViewState::default());
    // The output of `f` at 8 points from the right edge, as above; a wire by clicks from `c` goes through the middle first.
    let start = Vec2::new(port_of(&drawn, "f", false).x - 333.0, -10.0);
    let (ctx, mut canvas, _) = canvas_at(start, &shown);
    let c = canvas.screen_of(port_of(&drawn, "c", false));
    click_with(&ctx, &mut canvas, c, 0.0, egui::Modifiers::NONE, &shown);
    frame_shown(&ctx, &mut canvas, 0.15, vec![egui::Event::PointerMoved(Pos2::new(600.0, 200.0))], &shown);
    assert!(canvas.wiring_by_clicks());
    let from = canvas.screen_of(port_of(&drawn, "f", false));
    drag_to(&ctx, &mut canvas, (from, from - Vec2::new(0.0, 60.0), RIGHT), &shown);
    assert!(canvas.wiring.as_ref().is_some_and(|wiring| wiring.state == wiring::State::Dragging));
    hold(&ctx, &mut canvas, (0.4, 0.4), 4, &shown);
    near(canvas.viewport().1, start);
}

#[test]
fn a_rest_at_the_limit_does_not_count_when_the_view_has_room_again() {
    let shown = on_wire();
    let (ctx, mut canvas) = wire_by_clicks(&shown);
    hold(&ctx, &mut canvas, (2.0, 2.0), 40, &shown);
    near(canvas.viewport().1, Vec2::new(302.5, -10.0));
    // Five seconds there, then the corner: its first frame moves nothing, and a tenth of a second 22.5 units down.
    frame_shown(&ctx, &mut canvas, 9.0, vec![egui::Event::PointerMoved(Pos2::new(1332.0, 552.0))], &shown);
    near(canvas.viewport().1, Vec2::new(302.5, -10.0));
    hold(&ctx, &mut canvas, (9.0, 0.1), 2, &shown);
    near(canvas.viewport().1, Vec2::new(302.5, 12.5));
}

#[test]
fn a_click_near_an_edge_holds_the_view_for_the_time_of_a_double_click() {
    let shown = on_wire();
    let (ctx, mut canvas) = wire_by_clicks(&shown);
    // Over nothing, 8 points from the right edge. The press and the release in one frame, a tenth of a second after the last.
    frame_shown(&ctx, &mut canvas, 2.1, vec![button(RIGHT, true), button(RIGHT, false)], &shown);
    near(canvas.viewport().1, VIEW);
    // egui waits 0.3 s for the second click: at 2.35 s nothing moved; from 2.45 s, a tenth of a second is 22.5 units.
    hold(&ctx, &mut canvas, (2.1, 0.25), 5, &shown);
    near(canvas.viewport().1, VIEW);
    frame_shown(&ctx, &mut canvas, 2.45, Vec::new(), &shown);
    hold(&ctx, &mut canvas, (2.45, 0.1), 2, &shown);
    near(canvas.viewport().1, VIEW + Vec2::new(22.5, 0.0));
}

#[test]
fn a_wire_by_clicks_scrolls_with_no_keyboard_on_the_canvas_and_not_under_a_field_that_has_it() {
    let shown = on_wire();
    // As a wire started from the context menu: the press on its entry took the keyboard from the canvas.
    let (ctx, mut canvas) = wire_by_clicks(&shown);
    ctx.memory_mut(|memory| memory.focused().into_iter().for_each(|id| memory.surrender_focus(id)));
    hold(&ctx, &mut canvas, (2.0, 0.1), 2, &shown);
    near(canvas.viewport().1, VIEW + Vec2::new(22.5, 0.0));
    let field = egui::Id::unique("the field of a list");
    let origin = canvas.viewport().1;
    for at in 1..=3 {
        ctx.memory_mut(|memory| memory.request_focus(field));
        frame_shown(&ctx, &mut canvas, 2.1 + f64::from(at) * 0.05, Vec::new(), &shown);
    }
    near(canvas.viewport().1, origin);
}

#[test]
fn a_segment_dragged_to_the_edge_goes_as_far_as_the_pointer_and_the_view_together() {
    let shown = Shown::default();
    let (ctx, mut canvas, _) = canvas_at(VIEW, &shown);
    // The wire from `c` to `d` is at 72 units, (72 + 10) × 4 = 328 points down.
    let from = canvas.screen_of(Pos2::new(176.0, 72.0));
    assert_eq!(from.y, 328.0);
    drag_to(&ctx, &mut canvas, (from, from + Vec2::new(0.0, 60.0), Pos2::new(from.x, 552.0)), &shown);
    hold(&ctx, &mut canvas, (0.4, 0.1), 2, &shown);
    near(canvas.viewport().1, VIEW + Vec2::new(0.0, 22.5));
    // 224 points, 56 units, and the 22.5 of the view: 78.5, 80 on the grid.
    assert_eq!(canvas.rerouting.as_ref().map(|rerouting| rerouting.by), Some(8000));
}

#[test]
fn a_frame_resized_at_the_edge_grows_as_far_as_the_pointer_and_the_view_together() {
    let shown = Shown::default();
    // The right edge of the frame of the function, at 451 units: (451 - 200) × 4 = 1004 points.
    let start = Vec2::new(200.0, -10.0);
    let (ctx, mut canvas, drawn) = canvas_at(start, &shown);
    let from = canvas.screen_of(Pos2::new(451.0, 40.0));
    assert_eq!(from.x, 1004.0);
    let to = Pos2::new(1332.0, from.y);
    drag_to(&ctx, &mut canvas, (from, from + Vec2::new(40.0, 0.0), to), &shown);
    hold(&ctx, &mut canvas, (0.4, 0.1), 2, &shown);
    let intents = frame_shown(&ctx, &mut canvas, 0.6, vec![button(to, false)], &shown).2;
    // 328 points, 82 units, and the 22.5 of the view: 104.5, 104 on the grid. The size goes from the origin of the body.
    let body = &drawn.bodies[0];
    let size = ((45_100 - body.origin.0) / 100 + 104, (body.frame.1 + body.frame.3 - body.origin.1) / 100);
    assert_eq!(intents, vec![Intent::Resize { structure: None, size: Some(size) }]);
}

#[test]
fn a_structure_drawn_to_the_edge_by_clicks_or_by_a_drag_reaches_the_pointer() {
    let shown = Shown::default();
    let kind = labcraft_diagram::StructureKind::For;
    for clicks in [true, false] {
        let (ctx, mut canvas, _) = canvas_at(VIEW, &shown);
        canvas.draw_structure(NewStructure::of_a_hole(kind, &canvas.names_taken()), None);
        let from = canvas.screen_of(EMPTY);
        let intents = if clicks {
            click_with(&ctx, &mut canvas, from, 0.1, egui::Modifiers::NONE, &shown);
            frame_shown(&ctx, &mut canvas, 0.6, vec![egui::Event::PointerMoved(RIGHT)], &shown);
            hold(&ctx, &mut canvas, (0.6, 0.1), 2, &shown);
            click_with(&ctx, &mut canvas, RIGHT, 0.8, egui::Modifiers::NONE, &shown).1
        } else {
            drag_to(&ctx, &mut canvas, (from, from + Vec2::new(40.0, 20.0), RIGHT), &shown);
            hold(&ctx, &mut canvas, (0.4, 0.1), 2, &shown);
            frame_shown(&ctx, &mut canvas, 0.6, vec![button(RIGHT, false)], &shown).2
        };
        near(canvas.viewport().1, VIEW + Vec2::new(22.5, 0.0));
        // On the grid of 8 of the frame, from 19: the corner at 205 goes to 203, the other at 60 + 22.5 + 333 = 415.5 to 419.
        let Some(Intent::Structure { size, .. }) = intents.last() else { panic!("{intents:?}") };
        assert_eq!(size.0, 216, "by clicks: {clicks}");
    }
}

/// What a drag from `from`, in units, asks for when it is held a tenth of a second at 8 points from the right edge: the view
/// starts so that `from` is 200 units from its left edge, 800 points. The pointer goes 532 points, 133 units, and the view
/// 22.5: 155.5 units.
fn dragged_right(text: &str, from: impl Fn(&Drawing) -> Pos2) -> Vec<Intent> {
    let shown = Shown::default();
    let drawn = drawing(text, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let start = from(&drawn).to_vec2() - Vec2::new(200.0, 70.0);
    canvas.set_viewport(4.0, start);
    let from = canvas.screen_of(from(&drawn));
    let to = Pos2::new(1332.0, from.y);
    drag_to(&ctx, &mut canvas, (from, from + Vec2::new(40.0, 0.0), to), &shown);
    hold(&ctx, &mut canvas, (0.4, 0.1), 2, &shown);
    near(canvas.viewport().1, start + Vec2::new(22.5, 0.0));
    frame_shown(&ctx, &mut canvas, 0.6, vec![button(to, false)], &shown).2
}

#[test]
fn the_box_of_a_constant_dragged_to_the_edge_goes_as_far_as_the_pointer_and_the_view_together() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.add(x, 1.0)\n    y = core.neg(a)\n}\n";
    let held = |drawn: &Drawing| drawn.ports.iter().find(|port| port.name == "a.b").and_then(|port| port.constant).map(fields::units).unwrap();
    let intents = dragged_right(text, |drawn| held(drawn).center());
    let drawn = drawing(text, &ViewState::default());
    let x = ((held(&drawn).min.x + 155.5 - drawn.bodies[0].origin.0 as f32 / 100.0) / 8.0).round() as i64 * 8;
    assert!(matches!(intents.as_slice(), [Intent::NamedConstant { at: Some(at), size: None, .. }] if at.0 == x), "{x}: {intents:?}");
}

#[test]
fn a_text_enlarged_at_the_edge_grows_as_far_as_the_pointer_and_the_view_together() {
    let text =
        "labcraft 1\n\nuse string\n\nfn main() -> (line: string) {\n    parts = \"MEAS:VOLT:DC?\"\n    line = string.concat(parts, \"A\")\n}\n";
    let area = |drawn: &Drawing| drawn.placed.iter().find(|node| node.name == "parts").and_then(|node| node.constant).map(fields::units).unwrap();
    let intents = dragged_right(text, |drawn| area(drawn).max - Vec2::new(1.0, 1.0));
    let area = area(&drawing(text, &ViewState::default()));
    let width = ((area.width() + 155.5) / 8.0).round() as i64 * 8;
    assert!(matches!(intents.as_slice(), [Intent::ResizeConstant { size, at: None, .. }] if size.0 == width), "{width}: {intents:?}");
}
