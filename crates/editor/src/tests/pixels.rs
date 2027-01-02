//! What the canvas puts on the whole pixels of the screen (architecture 11.4, notation 7).

use super::*;
use crate::pixels::{Ends, Scale};
use labcraft_diagram::{Drawing, Shape};

/// Constants, defaults, a loop with its carries and its gathered array, wires of numbers, booleans and errors.
const LOOPED: &str = "labcraft 1

use core

fn main(speed: f64 = 20.0, step: f64 = 0.5, err: error = none) -> (last: f64, all: [f64], err: error) {
    g = 9.81
    k = core.mul(speed, 2.0)
    last, all = loop carry x = 0.0, carry v = k {
        fall = core.mul(g, step)
        slower = core.sub(v, fall)
        by = core.mul(v, step)
        next x = core.add(x, by)
        next v = slower
        done = core.lt(slower, 0.0)
        collect x
        until done
    }
}
";

/// The zooms and the pixels per point that the tests go through.
const ZOOMS: [f32; 5] = [0.65, 0.8, 1.0, 1.1, 1.25];
const SCREENS: [f32; 4] = [1.0, 1.25, 1.5, 2.0];

fn drawings() -> Vec<Arc<Drawing>> {
    vec![
        drawing(LOOPED, &ViewState::default()),
        drawing(ARMS, &ViewState::default()),
        drawing(ARMS, &ViewState { tabs: true, ..ViewState::default() }),
    ]
}

fn on_pixels(drawing: &Drawing, zoom: f32, screen: f32) -> Scale {
    Scale::on_pixels(zoom, screen, Arc::new(Ends::of(drawing)))
}

/// Hundredths of a unit in pixels.
fn pixels(value: i64, zoom: f32, screen: f32) -> f32 {
    value as f32 / 100.0 * zoom * screen
}

/// A line at 8 units. By hand: 8 × zoom × screen gives its place in pixels, its width × zoom × screen how wide it is; the nearest whole
/// width odd, 1.5 and 2.5 included, the middle of the pixel it is in; even, the nearest edge.
#[test]
fn a_line_goes_to_the_middle_of_a_pixel_or_between_two() {
    let drawing = drawing(ARMS, &ViewState::default());
    for (zoom, screen, [one, data, session, sheath]) in [
        // At 8: 1, 1.5, 2.5 and 4 wide.
        (1.0, 1.0, [8.5, 8.5, 8.5, 8.0]),
        // At 6.4: 0.8, 1.2, 2 and 3.2.
        (0.8, 1.0, [6.5, 6.5, 6.0, 6.5]),
        // At 10: 1.25, 1.875, 3.125 and 5.
        (1.25, 1.0, [10.5, 10.0, 10.5, 10.5]),
        // At 12: 1.5, 2.25, 3.75 and 6.
        (1.0, 1.5, [12.5, 12.0, 12.0, 12.0]),
        // At 9.6: 1.2, 1.8, 3 and 4.8.
        (0.8, 1.5, [9.5, 10.0, 9.5, 9.5]),
        // At 16: 2, 3, 5 and 8.
        (1.0, 2.0, [16.0, 16.5, 16.5, 16.0]),
        // At 12.8: 1.6, 2.4, 4 and 6.4.
        (0.8, 2.0, [13.0, 13.0, 13.0, 13.0]),
        // At 20: 2.5, 3.75, 6.25 and 10.
        (1.25, 2.0, [20.5, 20.0, 20.0, 20.0]),
    ] {
        let scale = on_pixels(&drawing, zoom, screen);
        for (width, expected) in [(100, one), (150, data), (250, session), (400, sheath)] {
            let at = pixels(scale.pixels().unwrap().line(800, width), zoom, screen);
            assert!((at - expected).abs() < 0.02, "{width} wide at {zoom} on {screen}: {at}, not {expected}");
        }
    }
}

/// The middle of the box of a small shape: of a terminal, whatever its family, or of a junction.
fn middle_of(shape: &Shape) -> Option<(i64, i64)> {
    match shape {
        Shape::Circle { x, y, .. } => Some((*x, *y)),
        Shape::Rect { x, y, width, height, .. } if *width.max(height) <= 800 => Some((x + width / 2, y + height / 2)),
        Shape::Poly { points, closed: true, .. } => {
            let (xs, ys) = (points.iter().map(|at| at.0), points.iter().map(|at| at.1));
            let (left, right, top, bottom) = (xs.clone().min()?, xs.max()?, ys.clone().min()?, ys.max()?);
            ((right - left).max(bottom - top) <= 800).then_some((left.midpoint(right), top.midpoint(bottom)))
        }
        _ => None,
    }
}

/// How many wires end on a terminal of `pairs`, each shape with what is painted of it, how many lines of constants and how many edges:
/// each on its terminal, and within half a pixel of its edge.
fn joined(pairs: &[(Shape, Shape)], zoom: f32, screen: f32) -> (usize, usize, usize) {
    let terminals: Vec<((i64, i64), (i64, i64))> = pairs.iter().filter_map(|(shape, fitted)| Some((middle_of(shape)?, middle_of(fitted)?))).collect();
    let (mut wires, mut constants, mut reached) = (0, 0, 0);
    for (shape, fitted) in pairs {
        match (shape, fitted) {
            (Shape::Wire { points, .. }, Shape::Wire { points: to, .. }) => {
                let ends = [(points[0], points[1], to[0]), (points[points.len() - 1], points[points.len() - 2], to[to.len() - 1])];
                for (end, _, to) in ends.into_iter().filter(|(end, before, _)| end.1 == before.1) {
                    for (_, terminal) in terminals.iter().filter(|(from, _)| *from == end) {
                        let apart = pixels(terminal.1 - to.1, zoom, screen).abs();
                        assert!(apart < 0.05, "the terminal at {end:?}: {apart} pixels, {zoom} on {screen}");
                        wires += 1;
                    }
                    for (_, to_edge) in edges(pairs).filter(|(edge, _)| *edge == end.0) {
                        let apart = pixels(to.0 - to_edge, zoom, screen).abs();
                        assert!(apart < 0.52, "the edge at {end:?}: {apart} pixels, {zoom} on {screen}");
                        reached += 1;
                    }
                }
            }
            // The line of a constant to a terminal: on its height, and ending beside it.
            (Shape::Poly { points, closed: false, .. }, Shape::Poly { points: to, .. }) if points.len() == 2 && points[0].1 == points[1].1 => {
                for (_, terminal) in terminals.iter().filter(|(from, _)| from.1 == points[1].1 && (from.0 - points[1].0).abs() <= 300) {
                    let apart = pixels(terminal.1 - to[1].1, zoom, screen).abs();
                    assert!(apart < 0.05, "the line of a constant at {:?}: {apart} pixels, {zoom} on {screen}", points[1]);
                    constants += 1;
                }
            }
            _ => {}
        }
    }
    (wires, constants, reached)
}

/// Each terminal, its wire or the line of its constant, and the edge where the wire ends, whatever the zoom and the screen.
#[test]
fn a_wire_its_terminal_and_the_edge_it_reaches_stay_joined() {
    for drawing in drawings() {
        for (zoom, screen) in ZOOMS.iter().flat_map(|&zoom| SCREENS.map(|screen| (zoom, screen))) {
            let scale = on_pixels(&drawing, zoom, screen);
            let fitted = drawing
                .groups
                .iter()
                .flat_map(|group| group.shapes.iter().cloned().zip(scale.in_arm(group.within).fitted(&drawing, &group.shapes).into_owned()));
            let found = joined(&fitted.collect::<Vec<_>>(), zoom, screen);
            assert!(found.0 > 0 && found.1 > 0 && found.2 > 0, "CONTROL: {found:?}");
        }
    }
}

/// While the square of a terminal slides, its terminals stay on its wires, which are drawn elsewhere than in the drawing: here of arrays and
/// of an error, 4 wide, where a wire of a number is 1.5.
#[test]
fn a_terminal_that_slides_stays_on_its_wire() {
    let text = "labcraft 1

use core

fn main(xs: [f64], err: error = none, k: f64 = 2.0) -> (out: [f64], err: error) {
    out = for v in xs {
        w = core.mul(v, k)
        collect w
    }
}
";
    let drawing = drawing(text, &ViewState::default());
    let port = drawing.ports.iter().position(|port| port.frame && port.placed.is_none() && port.caption == "xs").unwrap();
    for (zoom, screen) in ZOOMS.iter().flat_map(|&zoom| SCREENS.map(|screen| (zoom, screen))) {
        // 72 lower: no line of the drawing ends at that height.
        let slid = labcraft_diagram::preview_slide(&drawing, port, 7_200);
        let shapes: Vec<Shape> = slid.into_iter().flat_map(|(_, shapes)| shapes).collect();
        let scale = on_pixels(&drawing, zoom, screen).with_ends(|under| Arc::new(Ends::over(shapes.iter(), under)));
        let fitted = shapes.iter().cloned().zip(scale.fitted(&drawing, &shapes).into_owned());
        let found = joined(&fitted.collect::<Vec<_>>(), zoom, screen);
        assert!(found.0 > 0, "CONTROL: {found:?}");
    }
}

/// What a drag carries and the wires that follow it are painted as with whole pixels off, so that they stay joined; the rest stays on pixels.
#[test]
fn what_a_drag_carries_stays_on_its_wires() {
    let drawing = drawing(ARMS, &ViewState::default());
    let run = |whole: bool| {
        let ctx = context();
        install_fonts(&ctx);
        let mut canvas = Canvas::new();
        canvas.set_whole_pixels(whole);
        canvas.set_drawing(drawing.clone(), false);
        canvas.set_viewport(0.8, Vec2::ZERO);
        let node = drawing.placed.iter().find(|placed| placed.name == "a").unwrap();
        let at = Pos2::new((node.x + node.width / 2) as f32, (node.y + node.height / 2) as f32) * 0.008;
        let button =
            |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut painted = |time: f64, events: Vec<egui::Event>| {
            let mut raw = input(time);
            raw.events = events;
            meshes(&frame(&ctx, &mut canvas, &Shown::default(), raw).0)
        };
        painted(1.0, Vec::new());
        let before = painted(2.0, vec![egui::Event::PointerMoved(at)]);
        painted(2.1, vec![button(true)]);
        painted(2.2, vec![egui::Event::PointerMoved(at + Vec2::new(0.0, 7.0))]);
        (before, painted(2.3, vec![egui::Event::PointerMoved(at + Vec2::new(0.0, 14.0))]))
    };
    let (before, during) = run(true);
    let (_, plain) = run(false);
    let changed: Vec<_> = during.iter().filter(|mesh| !before.contains(mesh)).collect();
    assert!(changed.len() >= 3, "CONTROL: the node, its icon and its wires: {}", changed.len());
    assert!(changed.iter().all(|mesh| plain.contains(mesh)), "what moves is painted as with whole pixels off");
    assert!(during.iter().any(|mesh| !plain.contains(mesh)), "CONTROL: the rest is not");
}

/// The time to put a drawing on pixels grows with its size, not with its square: 50,000 squares on an edge, then their terminals, which a
/// scan of every square took 11 s in release. Here well under a second; the bound leaves room for a loaded machine.
#[test]
#[expect(clippy::disallowed_methods, reason = "a test, never run in WASM")]
fn a_drawing_of_many_squares_is_put_on_pixels_in_little_time() {
    let drawing = drawing(ARMS, &ViewState::default());
    let paint = labcraft_diagram::Paint::fill("wire.data");
    let heights = || (0..50_000).map(|nth| nth * 2_400);
    let squares = heights().map(|y| Shape::Rect { x: 0, y, width: 1_200, height: 1_200, radius: 200, paint });
    let terminals = heights().flat_map(|y| [-200, 1_400].map(|x| Shape::Circle { x, y: y + 600, radius: 300, paint }));
    let shapes: Vec<Shape> = squares.chain(terminals).collect();
    let started = std::time::Instant::now();
    assert_eq!(on_pixels(&drawing, 0.8, 1.0).fitted(&drawing, &shapes).len(), 150_000);
    assert!(started.elapsed() < std::time::Duration::from_secs(3), "{:?}", started.elapsed());
}

/// The dashes of a notifier, 4 and a gap of 2, from 0.3: at 100 %, on the pixels 0 to 4 and 6 to 10, which epaint fills from the middle of
/// the first to that of the last. At 40 %, 1.6 and 0.8 pixels leave no pixel for each gap: the dashes stay evenly spaced.
#[test]
fn dashes_are_on_pixels_where_their_gaps_have_one() {
    let drawing = drawing(ARMS, &ViewState::default());
    let drawn = |zoom: f32| {
        let (dash, gap) = (4.0 * zoom, 2.0 * zoom);
        let stroke = egui::Stroke::new(1.5, Color32::BLACK);
        let mut dashes = Vec::new();
        Painted::dashed_line_many(&[Pos2::new(0.3, 8.5), Pos2::new(0.3 + 5.0 * (dash + gap), 8.5)], stroke, dash, gap, &mut dashes);
        on_pixels(&drawing, zoom, 1.0).pixels().unwrap().dashes(&mut dashes, &[dash], &[gap]);
        let ends = |shape: &Painted| if let Painted::LineSegment { points: [a, b], .. } = shape { Some((a.x, b.x)) } else { None };
        dashes.iter().filter_map(ends).collect::<Vec<_>>()
    };
    let whole = drawn(1.0);
    assert!((whole[0].0 - 0.5).abs() < 0.01 && (whole[0].1 - 3.5).abs() < 0.01, "{whole:?}");
    assert!((whole[1].0 - 6.5).abs() < 0.01 && (whole[1].1 - 9.5).abs() < 0.01, "{whole:?}");
    let small = drawn(0.4);
    assert!(small.windows(2).all(|pair| (pair[1].0 - pair[0].0 - 2.4).abs() < 0.01), "{small:?}");
}

/// Two arms in tabs have their wires at one place: a terminal takes the wire of its own arm, 1.5 wide at 8.5 or 4 wide at 8, whichever
/// shows.
#[test]
fn a_terminal_takes_the_wire_of_its_arm() {
    let mut drawing = (*drawing(ARMS, &ViewState::default())).clone();
    let style = |width: i64| labcraft_diagram::WireStyle {
        token: "wire.data",
        width,
        pattern: labcraft_diagram::Pattern::Solid,
        core: None,
        ticks: 0,
        ground: "frame.fill.1",
    };
    let mut groups = drawing.groups[..2].to_vec();
    for (arm, (group, width)) in groups.iter_mut().zip([150, 400]).enumerate() {
        group.shapes = vec![Shape::Wire { points: vec![(0, 800), (4_000, 800)], style: style(width) }];
        group.within = Some(arm);
    }
    drawing.groups = groups;
    let dot = [Shape::Circle { x: 4_000, y: 800, radius: 300, paint: labcraft_diagram::Paint::fill("wire.data") }];
    for (arm, expected) in [(0, 850), (1, 800)] {
        let scale = on_pixels(&drawing, 1.0, 1.0).in_arm(Some(arm));
        let Shape::Circle { y, .. } = scale.fitted(&drawing, &dot)[0] else { panic!("a dot") };
        assert_eq!(y, expected, "arm {arm}");
    }
}

/// A thin fill keeps a pixel, wherever it falls: a bar of the terminal of a queue, 2 wide, at 40 %.
#[test]
fn a_thin_fill_never_vanishes() {
    let drawing = drawing(ARMS, &ViewState::default());
    let bars: Vec<Shape> = (0..100)
        .map(|nth| Shape::Rect { x: nth * 830, y: 10_000, width: 200, height: 600, radius: 0, paint: labcraft_diagram::Paint::fill("wire.data") })
        .collect();
    for shape in on_pixels(&drawing, 0.4, 1.0).fitted(&drawing, &bars).iter() {
        let Shape::Rect { width, .. } = shape else { panic!("a bar") };
        assert!(pixels(*width, 0.4, 1.0) > 0.98, "{width}");
    }
}

/// The left and the right edges of the boxes and of the blocks drawn, and where each goes.
fn edges(pairs: &[(Shape, Shape)]) -> impl Iterator<Item = (i64, i64)> {
    pairs
        .iter()
        .filter_map(|pair| match pair {
            (Shape::Rect { x, width, paint, .. }, Shape::Rect { x: to, width: wide, .. }) if *width > 800 && paint.stroke.is_some() => {
                Some([(*x, *to), (x + width, to + wide)])
            }
            (Shape::Outline { x, extent: (left, _, right, _), .. }, Shape::Poly { points, .. }) => {
                let across = points.iter().map(|at| at.0);
                Some([(x + left, across.clone().min()?), (x + right, across.max()?)])
            }
            _ => None,
        })
        .flatten()
}

/// The outline of a constant, rounded on its left, has its three straight sides on the middle of a pixel, where it was soft.
#[test]
fn the_outline_of_a_constant_is_on_pixels() {
    let drawing = &drawings()[0];
    for zoom in ZOOMS {
        let scale = on_pixels(drawing, zoom, 1.0);
        let mut found = 0;
        for group in &drawing.groups {
            for (shape, fitted) in group.shapes.iter().zip(scale.fitted(drawing, &group.shapes).iter()) {
                let (Shape::Poly { closed: true, paint, points: from }, Shape::Poly { points, .. }) = (shape, fitted) else { continue };
                if paint.fill_token() != Some("pill.fill") || from.len() < 10 {
                    continue;
                }
                let sides = [
                    points.iter().map(|at| at.0).max().unwrap(),
                    points.iter().map(|at| at.1).min().unwrap(),
                    points.iter().map(|at| at.1).max().unwrap(),
                ];
                for side in sides {
                    let at = pixels(side, zoom, 1.0);
                    assert!((at.rem_euclid(1.0) - 0.5).abs() < 0.02, "{at} at {zoom}");
                }
                found += 1;
            }
        }
        assert!(found > 0, "CONTROL");
    }
}

/// No shape goes further than a pixel, and two wires side by side stay apart.
#[test]
fn nothing_moves_by_more_than_a_pixel() {
    for drawing in drawings() {
        for (zoom, screen) in ZOOMS.iter().flat_map(|&zoom| SCREENS.map(|screen| (zoom, screen))) {
            let scale = on_pixels(&drawing, zoom, screen);
            for group in &drawing.groups {
                for (shape, fitted) in group.shapes.iter().zip(scale.fitted(&drawing, &group.shapes).iter()) {
                    let moved: Vec<(i64, i64)> = match (shape, fitted) {
                        (Shape::Wire { points: a, .. }, Shape::Wire { points: b, .. })
                        | (Shape::Poly { points: a, .. }, Shape::Poly { points: b, .. }) => {
                            a.iter().zip(b).map(|(a, b)| (b.0 - a.0, b.1 - a.1)).collect()
                        }
                        (Shape::Circle { x, y, .. }, Shape::Circle { x: to_x, y: to_y, .. })
                        | (Shape::Rect { x, y, .. }, Shape::Rect { x: to_x, y: to_y, .. })
                        | (Shape::Icon { x, y, .. }, Shape::Icon { x: to_x, y: to_y, .. }) => vec![(to_x - x, to_y - y)],
                        _ => Vec::new(),
                    };
                    for (x, y) in moved {
                        let far = pixels(x.abs().max(y.abs()), zoom, screen);
                        assert!(far <= 1.02, "{far} pixels at {zoom} on {screen}: {shape:?}");
                    }
                }
            }
            let line = |at: i64| scale.pixels().unwrap().line(at, 150);
            assert!((0..100).all(|nth| pixels(line((nth + 1) * 800) - line(nth * 800), zoom, screen) >= 3.98));
        }
    }
}

/// The icon of a call is a whole number of pixels from the corner of its node, the same for two calls wherever they stand.
#[test]
fn two_calls_of_a_function_have_their_icon_at_one_place() {
    let text = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    a = core.mul(x, 2.0)
    b = core.mul(a, 3.0)
    y = core.mul(b, 4.0)
}

layout {
    node a at (88, 48)
    node b at (184, 72)
    node y at (288, 128)
}
";
    let drawing = drawing(text, &ViewState::default());
    for (zoom, screen) in ZOOMS.iter().flat_map(|&zoom| SCREENS.map(|screen| (zoom, screen))) {
        let scale = on_pixels(&drawing, zoom, screen);
        let mut places = Vec::new();
        for group in drawing.groups.iter().filter(|group| group.is_node()) {
            let corner = group.shapes.iter().find_map(|shape| if let Shape::Outline { x, y, .. } = shape { Some((*x, *y)) } else { None });
            let icon = scale
                .fitted(&drawing, &group.shapes)
                .iter()
                .find_map(|shape| if let Shape::Icon { x, y, .. } = shape { Some((*x, *y)) } else { None });
            let (Some(corner), Some(icon)) = (corner, icon) else { continue };
            // The line of the corner is in the pixel that it starts in.
            let from = |icon: i64, corner: i64| pixels(icon, zoom, screen) - (pixels(corner, zoom, screen) + 0.01).floor();
            places.push((from(icon.0, corner.0), from(icon.1, corner.1)));
        }
        assert_eq!(places.len(), 3, "CONTROL");
        for &(x, y) in &places {
            assert!((x - x.round()).abs() < 0.03 && (y - y.round()).abs() < 0.03, "{x}, {y} at {zoom} on {screen}");
            assert_eq!((x.round(), y.round()), (places[0].0.round(), places[0].1.round()), "{zoom} on {screen}");
        }
    }
}

/// The ground of a name, which hides its wire, stays inside the line of a box of the same size, drawn before it: of the box at 10 and 20
/// high, at 80 % its line is in the pixels 8 and 24, so that the ground goes from 9 to 24.
#[test]
fn the_ground_of_a_name_leaves_the_line_of_its_box() {
    let drawing = drawing(ARMS, &ViewState::default());
    let ground = labcraft_diagram::Ground { token: "canvas.fill", x: 1000, y: 1000, width: 2000, height: 2000 };
    let name =
        Shape::Text { x: 1000, y: 2000, size: 900, width: 2000, runs: Vec::new(), detail: labcraft_diagram::Detail::Label, ground: Some(ground) };
    let fitted = on_pixels(&drawing, 0.8, 1.0).fitted(&drawing, &[name]).into_owned();
    let [Shape::Text { ground: Some(ground), .. }] = fitted.as_slice() else { panic!("a text") };
    assert_eq!((pixels(ground.x, 0.8, 1.0).round(), pixels(ground.x + ground.width, 0.8, 1.0).round()), (9.0, 24.0));
}

/// The meshes that the canvas paints.
fn meshes(shapes: &[ClippedShape]) -> Vec<Vec<Pos2>> {
    let painted = |clipped: &ClippedShape| match &clipped.shape {
        Painted::Mesh(mesh) => Some(mesh.vertices.iter().map(|vertex| vertex.pos).collect()),
        _ => None,
    };
    shapes.iter().filter_map(painted).collect()
}

/// The setting changed draws the canvas again at the next frame; off, as if it had never been on.
#[test]
fn the_setting_redraws_at_once_and_off_changes_nothing() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(ARMS, &ViewState::default()), false);
    canvas.set_viewport(0.8, Vec2::new(0.3, 0.7));
    let mut time = 1.0;
    let mut painted = |canvas: &mut Canvas| {
        time += 1.0;
        meshes(&frame(&ctx, canvas, &Shown::default(), input(time)).0)
    };
    painted(&mut canvas);
    let before = painted(&mut canvas);
    canvas.set_whole_pixels(true);
    assert_ne!(painted(&mut canvas), before);
    canvas.set_whole_pixels(false);
    assert_eq!(painted(&mut canvas), before);
}

/// A pan by a part of a pixel moves what is painted by whole ones, and where the view is stays as it was scrolled.
#[test]
fn a_pan_moves_the_drawing_by_whole_pixels() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_whole_pixels(true);
    canvas.set_drawing(drawing(ARMS, &ViewState::default()), false);
    canvas.set_viewport(0.8, Vec2::ZERO);
    frame(&ctx, &mut canvas, &Shown::default(), input(1.0));
    let first = meshes(&frame(&ctx, &mut canvas, &Shown::default(), input(2.0)).0);
    for (nth, by) in [0.3, 0.9, 1.7, 2.6].into_iter().enumerate() {
        let origin = Vec2::new(by, 0.0);
        canvas.set_viewport(0.8, origin);
        let now = meshes(&frame(&ctx, &mut canvas, &Shown::default(), input(3.0 + nth as f64)).0);
        assert_eq!(canvas.viewport().1, origin);
        // 0.24, 0.72, 1.36 and 2.08 pixels to the left.
        let expected = [0.0, 1.0, 1.0, 2.0][nth];
        for (from, to) in first.iter().flatten().zip(now.iter().flatten()) {
            assert!((from.x - to.x - expected).abs() < 0.01 && (from.y - to.y).abs() < 0.01, "{from:?} to {to:?} by {by}");
        }
    }
}

/// While the zoom moves, the shapes are where the drawing puts them, as with the setting off.
#[test]
fn a_zoom_that_moves_is_not_on_pixels() {
    let ctx = context();
    install_fonts(&ctx);
    let at = |whole: bool, after: f64| {
        let mut canvas = Canvas::new();
        canvas.set_whole_pixels(whole);
        canvas.set_drawing(drawing(ARMS, &ViewState::default()), false);
        canvas.set_viewport(1.0, Vec2::ZERO);
        frame(&ctx, &mut canvas, &Shown::default(), input(1.0));
        canvas.zoom_to(0.8);
        frame(&ctx, &mut canvas, &Shown::default(), input(2.0));
        meshes(&frame(&ctx, &mut canvas, &Shown::default(), input(2.0 + after)).0)
    };
    assert_eq!(at(true, 0.05), at(false, 0.05));
    assert_ne!(at(true, 0.5), at(false, 0.5));
}
