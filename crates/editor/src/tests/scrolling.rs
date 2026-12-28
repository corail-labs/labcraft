//! The scroll bars of the canvas (notation 2.6, "Scroll bars"; #383). The expected values are worked out by hand from the
//! rule of the notation: the thumb is the share of the extent that the view shows, at its place along it.

use super::*;
use crate::scroll::{Bars, MIN_THUMB, Span, extent, page, thumb, units_per_point};

fn span(start: f32, end: f32) -> Span {
    Span { start, end }
}

#[test]
fn the_extent_covers_the_drawing_and_the_view_and_a_view_that_shows_it_all_has_no_bar() {
    let drawing = span(0.0, 2000.0);
    assert_eq!(extent(drawing, span(0.0, 1000.0), 0.0), Some(span(0.0, 2000.0)));
    assert_eq!(extent(drawing, span(500.0, 1500.0), 0.0), Some(span(0.0, 2000.0)));
    // Panned past the drawing, the track widens to the view, and narrows back once it returns.
    assert_eq!(extent(drawing, span(1500.0, 2500.0), 0.0), Some(span(0.0, 2500.0)));
    assert_eq!(extent(drawing, span(-300.0, 700.0), 0.0), Some(span(-300.0, 2000.0)));
    // The whole drawing shows: no bar.
    assert_eq!(extent(drawing, span(-100.0, 3000.0), 0.0), None);
    assert_eq!(extent(drawing, span(0.0, 2000.0), 0.0), None);
}

#[test]
fn the_thumb_is_the_share_shown_at_its_place_at_two_zooms() {
    let all = span(0.0, 2000.0);
    // A track of 500 points. At the first zoom the view is 1000 units: half of the drawing, a thumb of 250.
    assert_eq!(thumb(all, span(0.0, 1000.0), 500.0), (0.0, 250.0));
    // Halfway along the 1000 units it can move: halfway along the 250 points the thumb can.
    assert_eq!(thumb(all, span(500.0, 1500.0), 500.0), (125.0, 250.0));
    assert_eq!(thumb(all, span(1000.0, 2000.0), 500.0), (250.0, 250.0));
    // At twice the zoom the view is 500 units: a quarter, a thumb of 125; 750 of 1500 units is halfway along 375.
    assert_eq!(thumb(all, span(0.0, 500.0), 500.0), (0.0, 125.0));
    assert_eq!(thumb(all, span(750.0, 1250.0), 500.0), (187.5, 125.0));
    // A view of a hundredth of a large drawing keeps a thumb to grab.
    assert_eq!(thumb(span(0.0, 100_000.0), span(0.0, 1000.0), 500.0), (0.0, MIN_THUMB));
}

#[test]
fn a_point_of_a_drag_and_a_click_on_the_track_move_the_view_by_hand_worked_amounts() {
    let all = span(0.0, 2000.0);
    // 1000 units to move in, 500 - 250 points for the thumb to move in: 4 units a point.
    assert_eq!(units_per_point(all, span(0.0, 1000.0), 500.0), 4.0);
    // A thumb of MIN_THUMB on a track of 500: 99,000 units over 476 points.
    assert_eq!(units_per_point(span(0.0, 100_000.0), span(0.0, 1000.0), 500.0), 99_000.0 / 476.0);
    // The view at 500 to 1500: its thumb from 125 to 375. Before it, one page back, to 0; after it, one page on, which
    // stops at 1000, the last start that the extent allows; on the thumb, nothing.
    let view = span(500.0, 1500.0);
    assert_eq!(page(all, view, 50.0, 500.0), 0.0);
    assert_eq!(page(all, view, 450.0, 500.0), 1000.0);
    assert_eq!(page(all, view, 200.0, 500.0), 500.0);
    // The view at 0 to 500 (twice the zoom), its thumb from 0 to 125: one page on is 500.
    assert_eq!(page(all, span(0.0, 500.0), 400.0, 500.0), 500.0);
}

/// A row of nine calls, wider than the canvas at 100 %.
pub(super) const LONG: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.neg(x)\n    b = core.neg(a)\n    c = core.neg(b)\n    d = core.neg(c)\n    e = core.neg(d)\n    f = core.neg(e)\n    g = core.neg(f)\n    h = core.neg(g)\n    y = core.neg(h)\n}\n";

/// A frame with these events; the rect of the canvas.
fn frame_rect(ctx: &egui::Context, canvas: &mut Canvas, time: f64, events: Vec<egui::Event>, shown: &Shown) -> Rect {
    let mut raw = input(time);
    raw.events = events;
    let mut rect = Rect::NOTHING;
    let output = ctx.run_ui(raw, |ui| rect = canvas.show(ui, Theme::Light, shown).response.rect);
    output.drop_without_applying_deltas();
    rect
}

pub(super) fn button(at: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE }
}

#[test]
fn a_drag_of_the_thumb_and_a_click_on_the_track_pan_and_a_drawing_that_fits_has_no_bar() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(LONG, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    let shown = Shown::default();
    // At 400 %, from 60 units over the top of the drawing: wider than the view, and the view past its top.
    canvas.set_viewport(4.0, Vec2::new(0.0, -60.0));
    let rect = frame_rect(&ctx, &mut canvas, 0.0, vec![egui::Event::PointerMoved(Pos2::new(600.0, 300.0))], &shown);
    // The numbers below are worked out by hand for this drawing, 470 × 116 units, on a canvas of 1340 × 560 points.
    assert_eq!((drawn.width, drawn.height, rect), (47000, 11600, Rect::from_min_size(Pos2::ZERO, Vec2::new(1340.0, 560.0))));
    // At 400 %, the view is 335 × 140 units, from -60 to 80 down: the drawing goes past it to the right, and the view
    // past the drawing at the top, so both bars show. The horizontal track: 2 points in from the left and the bottom,
    // 8 high, short of the corner that the vertical bar takes (8 and 2 more): 1326 long. Its thumb: 1326 × 335 / 470 =
    // 945.13 points, from the left; the view has 470 - 335 = 135 units to move in, the thumb 380.87 points: 0.35445 units
    // a point.
    let track = Rect::from_min_max(Pos2::new(2.0, 550.0), Pos2::new(1328.0, 558.0));
    let size = 945.13;
    // A drag of the thumb by 100 points to the right pans by 35.445 units.
    let grab = Pos2::new(track.min.x + size / 2.0, track.center().y);
    let steps = [
        vec![egui::Event::PointerMoved(grab), button(grab, true)],
        vec![egui::Event::PointerMoved(grab + Vec2::new(50.0, 0.0))],
        vec![egui::Event::PointerMoved(grab + Vec2::new(100.0, 3.0))],
        vec![egui::Event::PointerMoved(grab + Vec2::new(100.0, 3.0)), button(grab + Vec2::new(100.0, 3.0), false)],
    ];
    let mut intents = Vec::new();
    for (at, events) in steps.into_iter().enumerate() {
        let mut raw = input(0.1 + at as f64 * 0.1);
        raw.events = events;
        intents.extend(run_frame(&ctx, &mut canvas, raw, &shown).2);
    }
    let (zoom, origin) = canvas.viewport();
    assert_eq!(zoom, 4.0);
    assert!((origin.x - 35.445).abs() < 0.01, "{}", origin.x);
    assert_eq!(origin.y, -60.0, "the horizontal bar moves along x alone");
    assert_eq!(intents, Vec::new(), "a press on a bar selects nothing");
    // A click on the track after the thumb: one page, 335 units, on, which stops at 135, the last start the drawing allows.
    let after = Pos2::new(track.max.x - 4.0, track.center().y);
    let (_, intents) = click_with(&ctx, &mut canvas, after, 1.0, egui::Modifiers::NONE, &shown);
    assert_eq!(intents, Vec::new());
    let paged = canvas.viewport().1;
    assert!((paged.x - 135.0).abs() < 0.01, "{}", paged.x);
    // The vertical bar covers the view and the drawing, from -60 to 116, 176 units; its track 546 points, its thumb
    // 546 × 140 / 176 = 434.3 from the top. A click on the track under it: one page down, 140 units, which stops at
    // 116 - 140 = -24, the last start that extent allows.
    let below = Pos2::new(rect.max.x - 6.0, rect.max.y - 16.0);
    click_with(&ctx, &mut canvas, below, 1.4, egui::Modifiers::NONE, &shown);
    let down = canvas.viewport().1;
    assert!((down.y + 24.0).abs() < 0.01, "{}", down.y);
    // At 5 %, the whole drawing shows: no bar takes the click, and the view stays.
    canvas.set_viewport(0.05, Vec2::new(-100.0, -100.0));
    frame_rect(&ctx, &mut canvas, 2.0, vec![egui::Event::PointerMoved(Pos2::new(600.0, 300.0))], &shown);
    let bounds = view::bounds(&drawn, (0.0, 0.0));
    assert!(canvas.bars.bars(rect, bounds, (0.05, Vec2::new(-100.0, -100.0))).iter().all(Option::is_none));
    click_with(&ctx, &mut canvas, after, 2.2, egui::Modifiers::NONE, &shown);
    assert_eq!(canvas.viewport().1, Vec2::new(-100.0, -100.0));
}

#[test]
fn a_view_that_a_fit_makes_a_hair_short_of_the_drawing_has_no_bar() {
    // A canvas of 200 points and a drawing of 399.8 units: the fit's zoom, 200 / 399.8, gives a view that ends at
    // 399.79996 in 32-bit floats, a ten-thousandth of a point short. Within half a point, it shows the drawing.
    let rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 500.0));
    let bounds = Rect::from_min_size(Pos2::ZERO, Vec2::new(399.8, 100.0));
    let zoom = 200.0 / 399.8;
    assert!(Bars::default().bars(rect, bounds, (zoom, Vec2::ZERO)).iter().all(Option::is_none));
    // A whole point short is a bar.
    let short = Rect::from_min_size(Pos2::ZERO, Vec2::new(399.8 + 1.0 / zoom, 100.0));
    assert!(Bars::default().bars(rect, short, (zoom, Vec2::ZERO))[0].is_some());
}

#[test]
fn a_drag_from_the_track_outside_the_thumb_does_not_pan() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(LONG, &ViewState::default()), false);
    canvas.set_viewport(4.0, Vec2::new(0.0, -60.0));
    let shown = Shown::default();
    frame_rect(&ctx, &mut canvas, 0.0, vec![egui::Event::PointerMoved(Pos2::new(600.0, 300.0))], &shown);
    // On the horizontal track, after its thumb (which ends at 947 points), dragged 100 points to the left.
    let from = Pos2::new(1200.0, 554.0);
    let intents = drag_with(&ctx, &mut canvas, (from, from - Vec2::new(100.0, 0.0)), 0.1, &shown);
    assert_eq!((intents, canvas.viewport()), (Vec::new(), (4.0, Vec2::new(0.0, -60.0))));
}

#[test]
fn in_auto_the_bars_fade_once_the_pointer_leaves_and_always_keeps_them() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(LONG, &ViewState::default()), false);
    canvas.set_viewport(4.0, Vec2::new(0.0, -60.0));
    let thumbs = |shapes: &[ClippedShape]| count(shapes, |shape| matches!(shape, Painted::Rect(rect) if rect.corner_radius.nw == 4));
    let auto = Shown::default();
    let inside = vec![egui::Event::PointerMoved(Pos2::new(600.0, 300.0))];
    let (shapes, ..) = frame_shown(&ctx, &mut canvas, 0.0, inside, &auto);
    assert_eq!(thumbs(&shapes), 4, "two tracks and two thumbs while the pointer is over the canvas");
    // The pointer leaves the window at 0.5: the bars linger, and that frame asks for the one where they fade.
    let mut raw = input(0.5);
    raw.events = vec![egui::Event::PointerGone];
    let output = ctx.run_ui(raw, |ui| {
        canvas.show(ui, Theme::Light, &auto);
    });
    let delay = output.viewport_output.get(&egui::ViewportId::ROOT).map(|viewport| viewport.repaint_delay);
    output.drop_without_applying_deltas();
    assert!(delay.is_some_and(|delay| delay <= std::time::Duration::from_secs_f64(crate::scroll::LINGER)), "{delay:?}");
    let (shapes, ..) = frame_shown(&ctx, &mut canvas, 1.0, Vec::new(), &auto);
    assert_eq!(thumbs(&shapes), 4, "they linger");
    let (shapes, ..) = frame_shown(&ctx, &mut canvas, LINGER_AND_FADE, Vec::new(), &auto);
    assert_eq!(thumbs(&shapes), 0, "then fade out");
    let always = Shown { scroll_bars_always: true, ..Shown::default() };
    let (shapes, ..) = frame_shown(&ctx, &mut canvas, 3.0, Vec::new(), &always);
    assert_eq!(thumbs(&shapes), 4, "with the setting on `always`, they stay");
    // A move of the view by the host shows them again in `auto`.
    canvas.set_viewport(4.0, Vec2::new(40.0, -60.0));
    let (shapes, ..) = frame_shown(&ctx, &mut canvas, 4.0, Vec::new(), &auto);
    assert_eq!(thumbs(&shapes), 4);
}

/// Past the time that the bars linger and fade.
const LINGER_AND_FADE: f64 = crate::scroll::LINGER + crate::scroll::FADE + 0.01;
