//! The canvas without a window: a context run by hand, its output read back.

use std::borrow::Cow;
use std::sync::Arc;

use egui::epaint::text::{FontData, FontDefinitions};
use egui::epaint::{ClippedShape, Shape as Painted};
use egui::{FontFamily, Pos2, RawInput, Rect, Vec2};
use labcraft_check::{Checked, Content, Found, Libraries, LibrarySource, Origin, SourceFile, check};
use labcraft_diagram::{DiagramLimits, Drawing, Drawn, ViewState, draw};
use labcraft_types::{Interner, Limits, WireName};

use super::*;
use kit_i18n::{Said, says};

mod access;
mod branch_click;
mod click_selects;
mod clicks;
mod coming_back;
mod constants;
mod corners;
mod discs;
mod edge_scroll;
mod events;
mod function_edge;
mod gestures;
mod hints;
mod in_its_box;
mod inward;
mod lit;
mod menus;
mod named;
mod open;
mod output_stub;
mod pixels;
mod quick;
mod reframing;
mod scrolling;
mod small_zoom;
mod squares;
mod struct_fields;
mod structure_constants;
mod to_outputs;
mod to_the_edge;

struct Nothing;

impl Libraries for Nothing {
    fn find(&self, _: &str, _: Origin) -> Found {
        Found::NotFound
    }
}

const ARMS: &str = "labcraft 1

use core

fn main(x: f64, n: i64) -> (y: f64) {
    y = match n {
        0 => yield x
        1 => {
            a = core.add(x, 1.0)
            b = core.mul(a, 2.0)
            yield b
        }
        _ => yield 0.0
    }
}
";

fn drawing(text: &str, view: &ViewState) -> Arc<Drawing> {
    drawing_of(&[("main.lcf", text)], view)
}

/// The drawing of `text` stacked as before #279, with no wire straightened (`place.straighten` at 0): the wires that the
/// tests of rerouting and of values move or cover keep their bends.
fn stacked(text: &str) -> Arc<Drawing> {
    let mut style = labcraft_diagram::style::Style::default();
    style.numbers.straighten = 0;
    labcraft_diagram::style::scope(&Arc::new(style), || drawing(text, &ViewState::default()))
}

/// The drawing of `main.lcf` among `files`; a path `dev/open.lcf` puts a file in the sub-library `dev`, and `a/b/g.lcf`
/// one in `a.b`.
fn drawing_of(files: &[(&str, &str)], view: &ViewState) -> Arc<Drawing> {
    let (checked, names) = checked_of(files);
    let main = checked.files.iter().position(|file| file.shown == "main.lcf").unwrap();
    let Drawn::Drawing(drawing) = draw(&checked, main, &names, view, &DiagramLimits::default()) else { panic!("not drawn") };
    Arc::new(drawing)
}

/// The check of `files`, as [`drawing_of`] takes them.
fn checked_of(files: &[(&str, &str)]) -> (Checked, Interner) {
    let mut names = Interner::new();
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    for (shown, text) in files {
        let (library, shown) = shown.rsplit_once('/').map_or((None, *shown), |(library, file)| (Some(library), file));
        let file = SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) };
        match library {
            Some(library) => match root.sub_libraries.iter_mut().find(|sub| sub.name == library) {
                Some(sub) => sub.files.push(file),
                None => root
                    .sub_libraries
                    .push(LibrarySource { files: vec![file], ..LibrarySource::new(library.to_owned(), library.to_owned(), Origin::Project) }),
            },
            None => root.files.push(file),
        }
    }
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    (checked, names)
}

/// A context whose own families have a face, as a host gives them, since egui is built without its default fonts:
/// Hack for all, which a tooltip needs.
fn context() -> egui::Context {
    let ctx = egui::Context::default();
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert("hack".to_owned(), Arc::new(FontData::from_static(include_bytes!("../../../assets/fonts/Hack-Regular.ttf"))));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec!["hack".to_owned()]);
    }
    ctx.set_fonts(fonts);
    ctx
}

fn input(time: f64) -> RawInput {
    RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1340.0, 560.0))), time: Some(time), ..RawInput::default() }
}

fn frame(ctx: &egui::Context, canvas: &mut Canvas, shown: &Shown, input: RawInput) -> (Vec<ClippedShape>, Option<(String, usize)>) {
    frame_in(ctx, canvas, Theme::Light, shown, input)
}

/// [`frame`], in `theme`.
fn frame_in(ctx: &egui::Context, canvas: &mut Canvas, theme: Theme, shown: &Shown, input: RawInput) -> (Vec<ClippedShape>, Option<(String, usize)>) {
    let mut tab = None;
    let mut output = ctx.run_ui(input, |ui| tab = canvas.show(ui, theme, shown).tab);
    let shapes = std::mem::take(&mut output.shapes);
    output.drop_without_applying_deltas();
    (shapes, tab)
}

fn count(shapes: &[ClippedShape], what: fn(&Painted) -> bool) -> usize {
    shapes.iter().filter(|clipped| what(&clipped.shape)).count()
}

fn is_text(shape: &Painted) -> bool {
    matches!(shape, Painted::Text(_))
}

fn texts(shapes: &[ClippedShape]) -> Vec<String> {
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Painted::Text(text) => Some(text.galley.job.text.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_theme_gives_the_colours_of_notation_8() {
    assert_eq!(Theme::Light.color("wire.error"), Color32::from_rgb(0xAD, 0x3A, 0x0B));
    assert_eq!(Theme::Dark.color("wire.error"), Color32::from_rgb(0xFF, 0x8F, 0x5E));
    assert_eq!(Theme::Light.color("no.such"), Color32::from_rgb(255, 0, 255));
}

/// The canvas paints a drawing with the values it was drawn with, and only there: the colours of the thread are the
/// defaults again after.
#[test]
fn the_canvas_paints_with_the_values_of_its_drawing() {
    let background = |shapes: &[ClippedShape]| {
        shapes.iter().find_map(|clipped| match &clipped.shape {
            Painted::Rect(rect) => Some(rect.fill),
            _ => None,
        })
    };
    let ctx = context();
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(ARMS, &ViewState::default()), false);
    let (before, _) = frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    assert_eq!(background(&before), Some(Color32::from_rgb(0xF7, 0xF7, 0xF5)));
    let mut style = labcraft_diagram::style::Style::default();
    let fill = labcraft_diagram::theme::TOKENS.iter().position(|token| token.name == "canvas.fill").unwrap();
    style.colors[fill].0 = 0x102030;
    let mut other = (*drawing(ARMS, &ViewState::default())).clone();
    other.style = Arc::new(style);
    canvas.set_drawing(Arc::new(other), false);
    let (after, _) = frame(&ctx, &mut canvas, &Shown::default(), input(0.1));
    assert_eq!(background(&after), Some(Color32::from_rgb(0x10, 0x20, 0x30)));
    assert_eq!(Theme::Light.color("canvas.fill"), Color32::from_rgb(0xF7, 0xF7, 0xF5));
}

/// A host that never installed the fonts of the notation: the first frame paints no text and installs them, the next
/// paints its texts.
#[test]
fn the_canvas_installs_its_font_and_paints_without_text_until_then() {
    let ctx = context();
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(ARMS, &ViewState::default()), true);
    let (first, _) = frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    assert_eq!(count(&first, is_text), 0);
    assert!(count(&first, |shape| matches!(shape, Painted::Mesh(_))) > 0);
    let (second, _) = frame(&ctx, &mut canvas, &Shown::default(), input(0.1));
    assert!(has_family(&ctx));
    let shown = texts(&second);
    assert!(shown.contains(&"fn main".to_owned()), "{shown:?}");
}

/// Unfolded, the three arms each have their title; in tabs, the first is shown, the tab of another chooses it.
#[test]
fn a_click_on_a_tab_asks_for_its_arm() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let tabs = drawing(ARMS, &ViewState { tabs: true, ..ViewState::default() });
    canvas.set_drawing(tabs.clone(), true);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let (shapes, _) = frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    let (shapes, _) = if count(&shapes, is_text) == 0 { frame(&ctx, &mut canvas, &Shown::default(), input(0.05)) } else { (shapes, None) };
    // The nodes of the second arm do not show while the first is.
    let second =
        tabs.placed.iter().filter(|placed| placed.body == tabs.placed.iter().find(|p| !p.holds.is_empty()).map_or(0, |p| p.holds[1])).count();
    assert_eq!(second, 2);
    let first_count = count(&shapes, |shape| matches!(shape, Painted::Mesh(_)));
    // A click in the middle of the second tab.
    let tab = &tabs.tabs[1];
    let at = Pos2::new((tab.x + tab.width / 2) as f32 / 100.0, (tab.y + tab.height / 2) as f32 / 100.0);
    let press = |pressed: bool, time: f64| {
        let mut raw = input(time);
        raw.events = vec![
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE },
        ];
        raw
    };
    frame(&ctx, &mut canvas, &Shown::default(), press(true, 0.2));
    let (_, clicked) = frame(&ctx, &mut canvas, &Shown::default(), press(false, 0.25));
    let structure = tabs.arms[1].structure.clone();
    assert_eq!(clicked, Some((structure.clone(), 1)));
    // The host shows it: two nodes more than the arm of a single `yield`, primitives whose icons are meshes of their own.
    let shown = Shown { arms: [(structure, 1)].into(), ..Shown::default() };
    let (shapes, _) = frame(&ctx, &mut canvas, &shown, input(0.4));
    assert_eq!(
        count(&shapes, |shape| matches!(shape, Painted::Mesh(_))),
        first_count + 6,
        "two nodes, the icons of their primitives and their two wires"
    );
}

/// Notation 5.2: in tabs, only the arm shown is seen, so the mark of an error in another arm waits for its arm.
#[test]
fn the_mark_of_an_error_shows_with_its_arm() {
    let text = ARMS.replace("core.mul(a, 2.0)", "core.mul(a, true)");
    let (checked, names) = checked_of(&[("main.lcf", &text)]);
    let view = ViewState { tabs: true, ..ViewState::default() };
    let Drawn::Drawing(mut drawing) = draw(&checked, 0, &names, &view, &DiagramLimits::default()) else { panic!("not drawn") };
    labcraft_diagram::mark(&mut drawing, checked.report.diagnostics());
    assert_eq!(drawing.marks.len(), 1, "{:?}", drawing.marks);
    let structure = drawing.arms[1].structure.clone();
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(Arc::new(drawing), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    // Not the disc of its tab, which shows with every arm and has the ink of its `!` too.
    let (ink, of_a_disc) = (Theme::Light.color("mark.invalid"), Theme::Light.color("badge.text"));
    let has = |mesh: &egui::Mesh, ink| mesh.vertices.iter().any(|vertex| vertex.color == ink);
    let mut marked = |arm: usize, time: f64| {
        let shown = Shown { arms: [(structure.clone(), arm)].into(), ..Shown::default() };
        frame(&ctx, &mut canvas, &shown, input(time));
        let (painted, _) = frame(&ctx, &mut canvas, &shown, input(time + 0.05));
        leaves(&painted).iter().any(|shape| matches!(shape, Painted::Mesh(mesh) if has(mesh, ink) && !has(mesh, of_a_disc)))
    };
    assert_eq!([marked(1, 0.0), marked(0, 1.0), marked(2, 2.0)], [true, false, false]);
}

#[test]
fn a_new_drawing_glides_then_shows_its_wires() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let before = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n}\n";
    let after = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n";
    canvas.set_drawing(drawing(before, &ViewState::default()), true);
    frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    let meshes = |shapes: &[ClippedShape]| count(shapes, |shape| matches!(shape, Painted::Mesh(_)));
    let after = drawing(after, &ViewState::default());
    let wires = after.groups.iter().filter(|group| group.wire.is_some()).count();
    assert!(wires >= 2);
    let before_drawing = drawing(before, &ViewState::default());
    let glide = crate::view::Glide::between(&before_drawing, &after).expect("`y` moves right");
    let changed = (0..after.groups.len()).filter(|&i| after.groups[i].wire.is_some() && !glide.keeps_wire(i)).count();
    assert!(changed >= 2 && changed < wires, "the unchanged input wire stays while the changed wires wait: {changed}/{wires}");
    canvas.set_drawing(after.clone(), true);
    assert!(canvas.gliding());
    let (start, _) = frame(&ctx, &mut canvas, &Shown::default(), input(1.0));
    assert!(canvas.gliding());
    let (mid, _) = frame(&ctx, &mut canvas, &Shown::default(), input(1.0 + GLIDE_SECONDS / 2.0));
    assert!(canvas.gliding());
    let (end, _) = frame(&ctx, &mut canvas, &Shown::default(), input(1.0 + GLIDE_SECONDS));
    assert!(!canvas.gliding());
    // Unchanged wires stay painted during the glide; changed wires show at the end.
    assert_eq!(meshes(&mid), meshes(&start));
    assert_eq!(meshes(&end), meshes(&start) + changed);
    // No glide for another function, which the host says, nor when the system asks for reduced motion.
    canvas.set_drawing(before_drawing, false);
    assert!(!canvas.gliding());
    canvas.set_drawing(after, true);
    assert!(canvas.gliding());
    canvas.set_reduced_motion(true);
    assert!(!canvas.gliding());
    canvas.set_drawing(drawing(before, &ViewState::default()), true);
    assert!(!canvas.gliding());
}

/// #1539: halfway through a glide, wires whose route did not change (the shift of the whole drawing apart) stay painted
/// on the canvas while wires whose route changed wait until the glide ends.
#[test]
fn the_glide_keeps_unchanged_wires_and_hides_changed_ones() {
    let ctx = context();
    install_fonts(&ctx);
    let before = drawing(
        "labcraft 1\n\nuse core\n\nfn main(x: f64, y: f64) -> (out_a: f64, out_b: f64) {\n    u = core.add(x, 1.0)\n    out_a = core.mul(u, 2.0)\n    out_b = core.add(y, 1.0)\n}\n",
        &ViewState::default(),
    );
    let after = drawing(
        "labcraft 1\n\nuse core\n\nfn main(x: f64, y: f64) -> (out_a: f64, out_b: f64) {\n    u = core.add(x, 1.0)\n    out_a = core.mul(u, 2.0)\n    t = core.mul(y, 2.0)\n    out_b = core.add(t, 1.0)\n}\n",
        &ViewState::default(),
    );
    let glide = crate::view::Glide::between(&before, &after).expect("`out_b` moves right");
    let wire_group = |name: &str| after.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == name)).expect(name);
    let unchanged = wire_group("u");
    let changed = wire_group("t");
    assert!(glide.keeps_wire(unchanged), "wire `u` did not move and stays painted during the glide");
    assert!(!glide.keeps_wire(changed), "new wire `t` waits until the end of the glide");

    let mut canvas = Canvas::new();
    canvas.set_drawing(before, true);
    frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    canvas.set_drawing(after.clone(), true);
    frame(&ctx, &mut canvas, &Shown::default(), input(1.0));
    let (mid, _) = frame(&ctx, &mut canvas, &Shown::default(), input(1.0 + GLIDE_SECONDS / 2.0));
    assert!(canvas.gliding());
    let (end, _) = frame(&ctx, &mut canvas, &Shown::default(), input(1.0 + GLIDE_SECONDS));
    assert!(!canvas.gliding());

    // Locate each wire's mesh by its screen bounding box halfway through the glide and at the end.
    let (zoom, origin) = canvas.viewport();
    let wire_rect = |group_index: usize| {
        let mut rect = Rect::NOTHING;
        for shape in &after.groups[group_index].shapes {
            if let labcraft_diagram::Shape::Wire { points, .. } = shape {
                for &(x, y) in points {
                    rect.extend_with((Pos2::new(x as f32 / 100.0, y as f32 / 100.0) - origin) * zoom);
                }
            }
        }
        rect
    };
    let has_wire_mesh = |shapes: &[ClippedShape], expected: Rect| {
        leaves(shapes).iter().any(|shape| {
            let Painted::Mesh(mesh) = shape else { return false };
            let bounds = mesh.calc_bounds();
            (bounds.center() - expected.center()).length() < 4.0 && (bounds.width() - expected.width()).abs() < 8.0
        })
    };
    assert!(has_wire_mesh(&mid, wire_rect(unchanged)), "unchanged wire `u` is painted halfway through the glide");
    assert!(!has_wire_mesh(&mid, wire_rect(changed)), "changed wire `t` is not painted halfway through the glide");
    assert!(has_wire_mesh(&end, wire_rect(unchanged)), "unchanged wire `u` stays painted at the end");
    assert!(has_wire_mesh(&end, wire_rect(changed)), "changed wire `t` shows at the end");

    // A whole-drawing shift `(dx, dy) != (0, 0)` still recognizes wires whose route stayed the same modulo the shift.
    let shifted_before = drawing(
        "labcraft 1\n\nuse core\n\nfn main(x: f64, y: f64) -> (out_a: f64, out_b: f64) {\n    u = core.add(x, 1.0)\n    out_a = core.mul(u, 2.0)\n    out_b = core.add(y, 1.0)\n}\n",
        &ViewState::default(),
    );
    let shifted_after = drawing(
        "labcraft 1\n\nuse core\n\nfn main(x: f64, y: f64) -> (out_a: f64, out_b: f64) {\n    u = core.add(x, 1.0)\n    out_a = core.mul(u, 2.0)\n    out_b = core.add(y, 1.0)\n}\n\nlayout {\n    node out_b at (200, -120)\n}\n",
        &ViewState::default(),
    );
    let shift = labcraft_diagram::shift_between(&shifted_before, &shifted_after);
    assert_ne!(shift, (0, 0), "placing `out_b` above the frame shifts the whole drawing");
    let shifted_glide = crate::view::Glide::between(&shifted_before, &shifted_after).expect("`out_b` glides");
    let u_group = shifted_after.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "u")).expect("wire `u`");
    let y_group = shifted_after.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "y")).expect("wire `y`");
    assert!(shifted_glide.keeps_wire(u_group), "unchanged wire `u` stays painted across a whole-drawing shift {shift:?}");
    assert!(!shifted_glide.keeps_wire(y_group), "rerouted wire `y` waits until the glide ends");
}

#[test]
fn the_glide_eases_from_the_old_place() {
    let old = Drawing {
        placed: vec![labcraft_diagram::Placed {
            reach: (0, 0, 0, 0),
            key: "a".into(),
            folded: None,
            has_a_hole: false,
            x: 1000,
            y: 0,
            width: 0,
            height: 0,
            column: 0,
            rank: 0,
            body: 0,
            holds: Vec::new(),
            name: "a".into(),
            label: String::new(),
            label_box: None,
            name_box: None,
            element_box: None,
            line: 0,
            at: None,
            view: String::new(),
            over: 0,
            back: 0,
            least: (0, 0),
            size: None,
            callee: String::new(),
            opens: String::new(),
            what: "a".into(),
            calls: false,
            literal: String::new(),
            constant: None,
            in_box: None,
            opening: labcraft_diagram::Opening::Field,
            box_size: None,
            array: None,
            home: None,
            times_named: 0,
            open_wire: false,
            category: None,
            values: String::new(),
            held: Vec::new(),
            above: 0,
            below: 0,
            generics: Vec::new(),
            types: Vec::new(),
            unit_glyph: false,
            unit_written: false,
            coarse: labcraft_diagram::COARSE_NODE,
        }],
        ..Drawing::default()
    };
    let mut new = old.clone();
    new.placed[0].x = 3000;
    let mut glide = view::Glide::between(&old, &new).unwrap();
    assert!(!glide.advance(10.0));
    assert_eq!(glide.offsets(), [Vec2::new(-20.0, 0.0)]);
    assert!(!glide.advance(10.0 + GLIDE_SECONDS / 2.0));
    assert_eq!(glide.offsets(), [Vec2::new(-20.0 * 0.125, 0.0)]);
    assert!(glide.advance(10.0 + GLIDE_SECONDS));
    assert_eq!(glide.offsets(), [Vec2::ZERO]);
    assert!(view::Glide::between(&old, &old).is_none());
}

/// Zoomed in on a corner, the canvas paints only what it shows.
#[test]
fn only_what_the_viewport_shows_is_painted() {
    let ctx = context();
    install_fonts(&ctx);
    let mut text = String::from("labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a0 = core.add(x, 1.0)\n");
    for index in 1..200 {
        text.push_str(&format!("    a{index} = core.add(a{}, 1.0)\n", index - 1));
    }
    text.push_str("    y = a199\n}\n");
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(&text, &ViewState::default()), true);
    canvas.set_viewport(0.1, Vec2::ZERO);
    let (whole, _) = frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    canvas.set_viewport(2.0, Vec2::ZERO);
    let (corner, _) = frame(&ctx, &mut canvas, &Shown::default(), input(1.0));
    let meshes = |shapes: &[ClippedShape]| count(shapes, |shape| matches!(shape, Painted::Mesh(_)));
    assert!(meshes(&corner) * 5 < meshes(&whole), "{} {}", meshes(&corner), meshes(&whole));
    // A node more at the start of the chain moves every node: while they glide, still only those whose way crosses
    // the viewport.
    let moved = text.replace(
        "    a0 = core.add(x, 1.0)
",
        "    b = core.neg(x)
    a0 = core.add(b, 1.0)
",
    );
    canvas.set_drawing(drawing(&moved, &ViewState::default()), true);
    let (gliding, _) = frame(&ctx, &mut canvas, &Shown::default(), input(2.0));
    assert!(canvas.gliding());
    assert!(meshes(&gliding) * 5 < meshes(&whole), "{} {}", meshes(&gliding), meshes(&whole));
}

/// Notation 7: no name of a terminal below 75 %; below 40 %, nodes as plain rectangles and no texts but titles.
#[test]
fn the_zoom_decides_what_shows() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(ARMS, &ViewState::default()), true);
    let mut at = |zoom: f32, time: f64| {
        canvas.set_viewport(zoom, Vec2::ZERO);
        frame(&ctx, &mut canvas, &Shown::default(), input(time));
        let (shapes, _) = frame(&ctx, &mut canvas, &Shown::default(), input(time + 1.0));
        shapes
    };
    let near = texts(&at(1.0, 0.0));
    assert!(near.contains(&"x".to_owned()) && near.contains(&"fn main".to_owned()), "{near:?}");
    let middle = texts(&at(0.5, 10.0));
    // `n` names only a terminal of the function; `x` and `y` also name wires, which show.
    assert!(near.contains(&"n".to_owned()) && !middle.contains(&"n".to_owned()) && middle.contains(&"fn main".to_owned()), "{middle:?}");
    let far = at(0.3, 20.0);
    let far_texts = texts(&far);
    assert!(far_texts.contains(&"fn main".to_owned()) && far_texts.contains(&"match n".to_owned()), "{far_texts:?}");
    assert!(!far_texts.iter().any(|text| text == "add" || text == "+"), "{far_texts:?}");
    // The background, and each node that is not a structure as a plain rectangle.
    let drawn = drawing(ARMS, &ViewState::default());
    let nodes = drawn.placed.iter().filter(|placed| placed.holds.is_empty()).count();
    assert!(nodes >= 2);
    assert_eq!(count(&far, |shape| matches!(shape, Painted::Rect(_))), 1 + nodes);
    // At 100 %, the background and the ground of each name of a terminal of a frame (notation 5), which the far zoom
    // hides with the name.
    let grounds = drawn
        .groups
        .iter()
        .flat_map(|group| group.shapes.iter())
        .filter(|shape| matches!(shape, labcraft_diagram::Shape::Text { ground: Some(_), .. }))
        .count();
    assert!(grounds >= 3, "{grounds}");
    assert_eq!(count(&at(1.0, 30.0), |shape| matches!(shape, Painted::Rect(_))), 1 + grounds);
}

/// Notation 7, #269: below 40 %, the rectangle of a compact block keeps the colours of its body and its outline, in
/// both themes; a block that its file does not colour keeps `node.fill` and `node.stroke`.
#[test]
fn a_coarse_block_keeps_its_colours() {
    let main = "labcraft 1\n\nfn main(a: f64) -> (r: i64, s: i64) {\n    r = g(a)\n    s = h(a)\n}\n";
    let g = "labcraft 1\n\nfn g(x: f64) -> (n: i64) {\n    n = 1\n}\n\nterminals {\n    fill \"#9F1239\"\n    stroke \"#102030\"\n}\n";
    let h = "labcraft 1\n\nfn h(x: f64) -> (n: i64) {\n    n = 1\n}\n";
    let drawn = drawing_of(&[("main.lcf", main), ("g.lcf", g), ("h.lcf", h)], &ViewState::default());
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(0.3, Vec2::ZERO);
    for theme in [Theme::Light, Theme::Dark] {
        frame_in(&ctx, &mut canvas, theme, &Shown::default(), input(0.0));
        let (shapes, _) = frame_in(&ctx, &mut canvas, theme, &Shown::default(), input(1.0));
        let (zoom, view) = canvas.viewport();
        // The rectangle painted at the corner of the block of the call to `callee`: its fill and its outline.
        let painted = |callee: &str| {
            let placed = drawn.placed.iter().find(|placed| placed.opens == callee).expect("the call");
            let corner = canvas.rect.min + (Vec2::new(placed.x as f32, placed.y as f32) / 100.0 - view) * zoom;
            shapes
                .iter()
                .find_map(|clipped| match &clipped.shape {
                    Painted::Rect(rect) if (rect.rect.min - corner).length() < 0.01 => Some((rect.fill, rect.stroke.color)),
                    _ => None,
                })
                .expect("a plain rectangle")
        };
        assert_eq!(painted("g"), (Color32::from_rgb(0x9F, 0x12, 0x39), Color32::from_rgb(0x10, 0x20, 0x30)), "{theme:?}");
        assert_eq!(painted("h"), (theme.color("node.fill"), theme.color("node.stroke")), "{theme:?}");
    }
}

/// An icon that `check` only warns about (`LC5009`) draws within its grid, quickly: a text of size 100,000, at the
/// largest zoom, and a filled path left open, which the SVG fills as if closed.
#[test]
#[expect(clippy::disallowed_methods, reason = "a native test, never built for WASM, where the clock traps")]
fn a_hostile_icon_is_drawn_quickly_and_cut_to_its_grid() {
    let f = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n\nicon 32 {\n    text \"W\" at (16, 30) size 100000\n    path \"M4 4 L28 4 L16 28\" fill\n    path \"M4 28 L16 20 L28 28 L16 4 Z\" fill\n}\n";
    let main = "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    y = f(x)\n}\n";
    let drawn = drawing_of(&[("main.lcf", main), ("f.lcf", f)], &ViewState::default());
    assert_eq!(drawn.icons.len(), 1);
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn, false);
    for (zoom, time) in [(1.0, 0.0), (MAX_ZOOM, 1.0)] {
        canvas.set_viewport(zoom, Vec2::ZERO);
        let begun = std::time::Instant::now();
        let (shapes, _) = frame(&ctx, &mut canvas, &Shown::default(), input(time));
        let (shapes, _) = if texts(&shapes).is_empty() { frame(&ctx, &mut canvas, &Shown::default(), input(time + 0.5)) } else { (shapes, None) };
        assert!(begun.elapsed().as_secs_f64() < 2.0, "{:?}", begun.elapsed());
        // The text of the icon at twice its grid at most.
        let largest = shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Painted::Text(text) if text.galley.job.text == "W" => text.galley.job.sections.first().map(|section| section.format.font_id.size),
                _ => None,
            })
            .fold(0.0f32, f32::max);
        // Its square is the whole block of 40, which has no band (notation 3.2).
        assert!(largest > 0.0 && largest <= 64.0 * 40.0 / 32.0 * zoom + 0.01, "{largest}");
    }
}

/// A grid that is not square is painted as the SVG draws it (#580): a grid of 64 × 32 on a block of 40 without a band is
/// cut to an area of 40 × 20 (40 / 64 = 0.625 of its size), and a filled rect of the whole grid is centred in it.
#[test]
fn a_grid_that_is_not_square_is_painted_as_the_svg_draws_it() {
    let f = "labcraft 1\n\nfn f(x: f64) -> (y: f64) {\n    y = x\n}\n\nicon 64 32 {\n    rect (0, 0) (64, 32) fill\n}\n";
    let main = "labcraft 1\n\nfn main(x: f64) -> (y: f64) {\n    y = f(x)\n}\n";
    let drawn = drawing_of(&[("main.lcf", main), ("f.lcf", f)], &ViewState::default());
    assert_eq!(drawn.icons.len(), 1);
    let ctx = context();
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn, false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let (shapes, _) = frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    let (clip, mesh) = shapes
        .iter()
        .find_map(|clipped| match &clipped.shape {
            Painted::Mesh(mesh) if (clipped.clip_rect.width() - 40.0).abs() < 0.01 && (clipped.clip_rect.height() - 20.0).abs() < 0.01 => {
                Some((clipped.clip_rect, mesh.clone()))
            }
            _ => None,
        })
        .unwrap();
    let bounds = mesh.vertices.iter().fold(Rect::NOTHING, |bounds, vertex| bounds.union(Rect::from_min_max(vertex.pos, vertex.pos)));
    assert!((bounds.center() - clip.center()).length() < 0.01, "{bounds:?} {clip:?}");
    // The rect of the whole grid, 40 × 20, with half its stroke (1.5 × 0.625) and the feathering of epaint outside.
    assert!(bounds.width() > 40.0 && bounds.width() < 43.0 && bounds.height() > 20.0 && bounds.height() < 23.0, "{bounds:?}");
}

/// A polygon that is not convex is filled as the SVG fills it: its triangles cover its area, no more.
#[test]
fn a_concave_polygon_is_cut_into_its_ears() {
    // An arrow head of 4 points, its notch at (16, 20). Its area, by the shoelace formula worked by hand:
    // (80 - 448) + (448 - 560) + (112 - 448) + (448 - 16) = -384, half of it 192.
    let points = [Pos2::new(4.0, 28.0), Pos2::new(16.0, 20.0), Pos2::new(28.0, 28.0), Pos2::new(16.0, 4.0)];
    let mut mesh = egui::epaint::Mesh::default();
    paint::fill_polygon(&points, Color32::WHITE, &mut mesh);
    let area: f32 = mesh
        .indices
        .chunks(3)
        .map(|triangle| {
            let [a, b, c] = [0, 1, 2].map(|corner| mesh.vertices[triangle[corner] as usize].pos);
            ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.0
        })
        .sum();
    assert_eq!(area, 192.0);
}

#[test]
fn a_concave_polygon_past_512_points_covers_its_area() {
    let mesh_area = |points: &[Pos2]| {
        let mut mesh = egui::epaint::Mesh::default();
        paint::fill_polygon(points, Color32::WHITE, &mut mesh);
        mesh.indices
            .chunks(3)
            .map(|triangle| {
                let [a, b, c] = [0, 1, 2].map(|corner| mesh.vertices[triangle[corner] as usize].pos);
                ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.0
            })
            .sum::<f32>()
    };
    // A comb of 128 teeth (514 points): 128 teeth of 1 x 1 plus a base of 255 x 1 = 383.
    let mut points = Vec::with_capacity(514);
    for i in 0..128 {
        let x = (2 * i) as f32;
        points.extend([Pos2::new(x, 1.0), Pos2::new(x, 0.0), Pos2::new(x + 1.0, 0.0), Pos2::new(x + 1.0, 1.0)]);
    }
    points.extend([Pos2::new(255.0, 2.0), Pos2::new(0.0, 2.0)]);
    assert_eq!(points.len(), 514);
    assert_eq!(mesh_area(&points), 383.0);

    // The mirrored comb has corners lying exactly on ear edges and must cover the same area.
    let mirrored: Vec<Pos2> = points.iter().map(|p| Pos2::new(-p.x, p.y)).collect();
    assert_eq!(mesh_area(&mirrored), 383.0);
}

#[test]
fn a_large_spiral_stops_at_the_ear_check_bound() {
    let half = 2_048;
    let mut points = Vec::with_capacity(half * 2);
    for i in 0..half {
        let theta = (i as f32) * 0.1;
        let r = 40.0 + 16.0 * theta / std::f32::consts::TAU;
        points.push(Pos2::new(r * theta.cos(), r * theta.sin()));
    }
    for i in (0..half).rev() {
        let theta = (i as f32) * 0.1;
        let r = 32.0 + 16.0 * theta / std::f32::consts::TAU;
        points.push(Pos2::new(r * theta.cos(), r * theta.sin()));
    }
    let mut mesh = egui::epaint::Mesh::default();
    let checks = paint::fill_polygon_bounded(&points, Color32::WHITE, &mut mesh, paint::MAX_EAR_CHECKS);
    assert_eq!(checks, paint::MAX_EAR_CHECKS);
    assert_eq!(mesh.indices.len(), (points.len() - 2) * 3);
}

#[test]
fn the_first_frame_fits_the_drawing_at_100_percent_at_most() {
    let ctx = context();
    let mut canvas = Canvas::new();
    let drawn = drawing(ARMS, &ViewState::default());
    canvas.set_drawing(drawn.clone(), true);
    frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    let (zoom, origin) = canvas.viewport();
    assert!(zoom <= 1.0);
    // Smaller than the canvas: centred.
    let size = Vec2::new(drawn.width as f32, drawn.height as f32) / 100.0;
    assert!((origin + (Vec2::new(1340.0, 560.0) / zoom - size) / 2.0).length() < 0.01, "{origin:?}");
}

/// Notation 7: the view of a function that opens. Where the whole holds at 75 % or more, that of a fit; else 100 % from its left
/// edge, the middle of its inputs in the middle of the canvas as far as the drawing goes. The same again after a change of
/// size, until a fit is asked.
#[test]
fn a_large_function_opens_at_100_percent_on_its_inputs() {
    let ctx = context();
    let canvas_size = Vec2::new(1340.0, 560.0);
    let rows = |rows: usize, calls: usize| {
        let list = |name: &str| (0..rows).map(|row| format!("{name}{row}: f64")).collect::<Vec<_>>().join(", ");
        let mut text = format!("labcraft 1\n\nuse core\n\nfn main({}) -> ({}) {{\n", list("x"), list("y"));
        for row in 0..rows {
            for call in 0..calls {
                let from = if call == 0 { format!("x{row}") } else { format!("r{row}s{}", call - 1) };
                text.push_str(&format!("    r{row}s{call} = core.neg({from})\n"));
            }
            text.push_str(&format!("    y{row} = core.neg(r{row}s{})\n", calls - 1));
        }
        drawing(&(text + "}\n"), &ViewState::default())
    };
    let mut seen = [0, 0, 0];
    for (count, calls) in [(1, 2), (1, 12), (1, 120), (4, 2), (8, 4), (8, 120), (30, 20)] {
        let drawn = rows(count, calls);
        let size = Vec2::new(drawn.width as f32, drawn.height as f32) / 100.0;
        let whole = (canvas_size.x / size.x).min(canvas_size.y / size.y).min(1.0);
        let mut fitted = Canvas::new();
        fitted.set_drawing(drawn.clone(), false);
        frame(&ctx, &mut fitted, &Shown::default(), input(0.0));
        assert!((fitted.viewport().0 - whole).abs() < 0.001);
        let mut canvas = Canvas::new();
        canvas.set_drawing(drawn.clone(), false);
        canvas.open();
        frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
        let (zoom, origin) = canvas.viewport();
        if whole >= 0.75 {
            seen[0] += 1;
            assert_eq!(canvas.viewport(), fitted.viewport(), "{count} by {calls}");
        } else {
            let heights: Vec<i64> =
                (0..count).map(|row| drawn.ports.iter().find(|port| port.placed.is_none() && port.caption == format!("x{row}")).unwrap().y).collect();
            let middle = (heights.iter().min().unwrap() + heights.iter().max().unwrap()) as f32 / 200.0;
            let tall = size.y > canvas_size.y;
            seen[if tall { 2 } else { 1 }] += 1;
            let top = if tall { (middle - 280.0).max(0.0).min(size.y - 560.0) } else { (size.y - 560.0) / 2.0 };
            assert_eq!((zoom, origin.x), (1.0, ((size.x - 1340.0) / 2.0).min(0.0)), "{count} by {calls}");
            assert!((origin.y - top).abs() < 0.01, "{count} by {calls}: {origin:?}, not {top}");
        }
        assert_eq!(canvas.zoom_to_keep(), Some(None), "nobody chose it");
        canvas.fit_again();
        frame(&ctx, &mut canvas, &Shown::default(), input(0.1));
        assert_eq!(canvas.viewport(), (zoom, origin));
        canvas.fit();
        canvas.fit_again();
        frame(&ctx, &mut canvas, &Shown::default(), input(0.2));
        assert_eq!(canvas.viewport(), fitted.viewport());
    }
    assert!(seen.iter().all(|&seen| seen > 0), "each of the three ways to open is met: {seen:?}");
}

/// Notation 2 and 7: that view starts at the left edge of the drawing, so the defaults, which stand outside of the frame, are seen
/// whole, and so is the `?` of an input without one.
#[test]
fn a_large_function_opens_with_the_defaults_of_its_inputs_in_view() {
    let ctx = context();
    let mut text = String::from("labcraft 1\n\nuse core\n\nfn main(gain: f64 = 1234.5, x: f64) -> (y: f64) {\n    r0 = core.mul(x, gain)\n");
    for call in 1..40 {
        text.push_str(&format!("    r{call} = core.neg(r{})\n", call - 1));
    }
    text.push_str("    y = core.neg(r39)\n}\n");
    let drawn = drawing(&text, &ViewState::default());
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    canvas.open();
    frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    let (zoom, origin) = canvas.viewport();
    assert_eq!(zoom, 1.0, "too large to be shown whole");
    let view = egui::Rect::from_min_size(origin.to_pos2(), Vec2::new(1340.0, 560.0));
    let edge = drawn.ports.iter().find(|port| port.placed.is_none() && port.caption == "gain").expect("the input").x;
    let boxed = drawn.ports.iter().filter_map(|port| port.constant).find(|area| area.0 < edge).expect("its default, left of the edge");
    let (left, top, width, height) = (boxed.0 as f32 / 100.0, boxed.1 as f32 / 100.0, boxed.2 as f32 / 100.0, boxed.3 as f32 / 100.0);
    let boxed = egui::Rect::from_min_size(egui::pos2(left, top), Vec2::new(width, height));
    assert!(view.contains_rect(boxed), "{boxed:?} in {view:?}");
}

/// A selection given back comes into view when nothing of it is seen, a wire alone too; else the view stays.
#[test]
fn the_selection_comes_into_view_only_when_nothing_of_it_is_seen() {
    let text =
        "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.add(x, 1.0)\n    b = core.mul(a, 2.0)\n    y = core.neg(b)\n}\n";
    let nodes = Selection { nodes: vec!["a".to_owned()], ..Selection::default() };
    let wires = Selection { wires: vec![labcraft_types::WireName::new("a -> b.a".to_owned())], ..Selection::default() };
    for selection in [nodes, wires] {
        let ctx = context();
        let mut canvas = Canvas::new();
        let drawn = drawing(text, &ViewState::default());
        canvas.set_drawing(drawn.clone(), true);
        let shown = Shown { selection, ..Shown::default() };
        frame(&ctx, &mut canvas, &shown, input(0.0));
        let areas = crate::select::areas(&drawn, &canvas.found);
        assert!(!areas.is_empty(), "{:?}", shown.selection);
        let sees = |canvas: &Canvas| areas.iter().any(|area| canvas.viewport.seen(Vec2::new(1340.0, 560.0)).intersects(*area));
        let (_, whole) = canvas.viewport();
        canvas.reveal_selection();
        frame(&ctx, &mut canvas, &shown, input(1.0));
        assert_eq!(canvas.viewport().1, whole, "{:?} is seen", shown.selection);
        // A field that the host draws over it: a node under it is not seen, and one beside it is.
        if !shown.selection.nodes.is_empty() {
            for (left, moves) in [(20_000.0, false), (-10_000.0, true)] {
                canvas.cover(Some(Rect::from_min_size(Pos2::new(left, -10_000.0), Vec2::splat(20_000.0))));
                canvas.reveal_selection();
                frame(&ctx, &mut canvas, &shown, input(1.5));
                assert_eq!(canvas.viewport().1 != whole, moves);
            }
            canvas.cover(None);
        }
        canvas.viewport.origin += Vec2::new(5000.0, 5000.0);
        assert!(!sees(&canvas));
        canvas.reveal_selection();
        frame(&ctx, &mut canvas, &shown, input(2.0));
        assert!(sees(&canvas), "{:?}", shown.selection);
    }
}

/// A use found is brought to the middle of the canvas, seen already or not, at the zoom that the canvas has.
#[test]
fn a_selection_centred_moves_though_it_is_seen() {
    let ctx = context();
    let mut canvas = Canvas::new();
    let drawn = drawing(ARMS, &ViewState::default());
    canvas.set_drawing(drawn.clone(), true);
    let shown = Shown { selection: Selection { nodes: vec!["b".to_owned()], ..Selection::default() }, ..Shown::default() };
    frame(&ctx, &mut canvas, &shown, input(0.0));
    let (zoom, _) = canvas.viewport();
    let b = centre_of(&drawn, "b");
    for (time, away) in [(1.0, 30.0), (2.0, 5000.0)] {
        canvas.viewport.origin += Vec2::splat(away);
        canvas.centre_selection();
        frame(&ctx, &mut canvas, &shown, input(time));
        let (now, origin) = canvas.viewport();
        let middle = origin.to_pos2() + Vec2::new(1340.0, 560.0) / now / 2.0;
        assert!(now == zoom && (middle - b).length() < 1.0, "{middle:?}, {b:?}");
    }
}

/// The arms in tabs around a node: that of its structure, and none unfolded or outside a structure.
#[test]
fn the_arms_around_a_node_are_those_of_its_tabs() {
    let mut canvas = Canvas::new();
    let tabs = drawing(ARMS, &ViewState { tabs: true, ..ViewState::default() });
    canvas.set_drawing(tabs.clone(), true);
    assert_eq!(canvas.arms_around("b"), [(tabs.arms[1].structure.clone(), 1)]);
    for outside in ["y", "nothing", ""] {
        assert!(canvas.arms_around(outside).is_empty(), "{outside}");
    }
    let structure = tabs.placed.iter().find(|node| node.key == tabs.arms[1].structure).map(|node| node.name.clone()).unwrap_or_default();
    assert_eq!(canvas.structure_in_tabs(&structure).as_ref(), Some(&tabs.arms[1].structure));
    for other in ["b", "nothing", ""] {
        assert_eq!(canvas.structure_in_tabs(other), None, "{other}");
    }
}

/// The function whose uses are looked for: that of the one call selected, a primitive too; none with nothing selected; else why.
#[test]
fn the_uses_looked_for_are_those_of_the_call_selected() {
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(ARMS, &ViewState::default()), true);
    let of = |nodes: &[&str]| canvas.called_by(&Selection { nodes: nodes.iter().map(|&name| name.to_owned()).collect(), ..Selection::default() });
    assert_eq!(of(&["a"]), Ok(Some("core.add".to_owned())));
    assert_eq!(of(&[]), Ok(None));
    assert!(of(&["a", "b"]).is_err() && of(&["y"]).is_err());
}

/// A path of an icon: its curves in points, closed where it closes.
#[test]
fn a_path_is_flattened_into_its_subpaths() {
    let segments = labcraft_check::path_segments("M7 21 A9 9 0 0 1 25 21 M0 0 L4 0 L4 4 Z").unwrap();
    let parts = paint::subpaths(&segments);
    assert_eq!(parts.len(), 2);
    let (arc, closed) = &parts[0];
    assert!(!closed);
    // Every point of the arc 9 from its center, the top reached.
    assert!(arc.iter().all(|&(x, y)| (((x - 16.0).powi(2) + (y - 21.0).powi(2)).sqrt() - 9.0).abs() < 1e-9));
    assert!(arc.iter().any(|&(x, y)| (x - 16.0).abs() < 1e-9 && (y - 12.0).abs() < 1e-9));
    assert_eq!(parts[1], (vec![(0.0, 0.0), (4.0, 0.0), (4.0, 4.0)], true));
}

const DOUBLE: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.mul(x, 2.0)\n}\n";

/// The values of a run of `main` with `x` in and `y` out, over `drawing`, as `diagram` works them out.
fn values_of(drawing: &Drawing, x: f64, y: f64) -> Arc<Overlay> {
    let trace = format!(
        "{{\"schema\":\"labcraft-trace/1\",\"run\":\"r1\",\"function\":\"main\",\"mode\":\"deterministic\",\"files\":[]}}\n\
         {{\"seq\":1,\"t_ms\":0.0,\"event\":\"call\",\"frame\":0,\"function\":\"main\",\"in\":[{{\"name\":\"x\",\"type\":\"f64\",\"value\":{x:?}}}],\"types\":{{\"y\":\"f64\"}}}}\n\
         {{\"seq\":2,\"t_ms\":0.0,\"event\":\"ran\",\"frame\":0,\"node\":\"y\",\"out\":{{\"y\":{y:?}}}}}\n\
         {{\"seq\":3,\"t_ms\":0.0,\"event\":\"end\",\"status\":\"ok\"}}\n"
    );
    let mut reader = labcraft_trace::Reader::new(labcraft_diagram::expected(drawing), labcraft_trace::ReadLimits::default());
    reader.feed(trace.as_bytes());
    let read = reader.finish();
    Arc::new(labcraft_diagram::values(drawing, &read, &labcraft_diagram::Judged::default(), &labcraft_diagram::Choice::default()))
}

#[test]
fn the_values_of_a_run_show_over_their_drawing_and_hide_with_their_button() {
    let ctx = context();
    let mut canvas = Canvas::new();
    let drawn = drawing(DOUBLE, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    let shown = Shown::default();
    // The first frame installs the fonts.
    frame(&ctx, &mut canvas, &shown, input(0.0));
    let (none, _) = frame(&ctx, &mut canvas, &shown, input(0.2));
    assert!(!texts(&none).iter().any(|text| text == "21.5"), "{:?}", texts(&none));
    canvas.set_values(Some(values_of(&drawn, 10.75, 21.5)), None);
    let (with, _) = frame(&ctx, &mut canvas, &shown, input(0.4));
    let painted = texts(&with);
    assert!(painted.iter().any(|text| text == "21.5") && painted.iter().any(|text| text == "10.75"), "{painted:?}");
    // The button hides them, and shows them again.
    canvas.set_values_shown(false);
    let (hidden, _) = frame(&ctx, &mut canvas, &shown, input(0.6));
    assert!(!texts(&hidden).iter().any(|text| text == "21.5"));
    canvas.set_values_shown(true);
    // Below `zoom.values`, no bubble (notation 7).
    canvas.set_viewport(0.45, Vec2::ZERO);
    // A frame for the zoom to settle.
    frame(&ctx, &mut canvas, &shown, input(0.8));
    let (far, _) = frame(&ctx, &mut canvas, &shown, input(1.0));
    assert!(!texts(&far).iter().any(|text| text == "21.5"), "{:?}", texts(&far));
    canvas.set_viewport(1.0, Vec2::ZERO);
    frame(&ctx, &mut canvas, &shown, input(1.2));
    let (near, _) = frame(&ctx, &mut canvas, &shown, input(1.4));
    assert!(texts(&near).iter().any(|text| text == "21.5"));
    // A new drawing comes without the values of the one before.
    canvas.set_drawing(drawing(DOUBLE, &ViewState::default()), false);
    let (after, _) = frame(&ctx, &mut canvas, &shown, input(1.6));
    assert!(!texts(&after).iter().any(|text| text == "21.5"));
}

const COUNT: &str = "labcraft 1\n\nuse core\n\nfn main() -> (n: f64) {\n    n = loop carry i = 0.0 {\n        m = core.add(i, 1.0)\n        \
                     done = core.ge(m, 3.0)\n        next i = m\n        until done\n    }\n}\n";

/// A run of `COUNT` by hand: 3 iterations, `m` 1, 2, 3, `done` true at the last.
fn run_of_count(drawing: &Drawing) -> (Arc<Overlay>, Arc<labcraft_diagram::Trace>) {
    let mut lines = vec![
        r#"{"schema":"labcraft-trace/1","run":"r1","function":"main","mode":"deterministic","files":[]}"#.to_owned(),
        r#"{"seq":1,"t_ms":0.0,"event":"call","frame":0,"function":"main","in":[],"types":{"n":"f64","m":"f64","done":"bool"}}"#.to_owned(),
    ];
    for k in 0..3u32 {
        let m = f64::from(k + 1);
        lines
            .push(format!(r#"{{"seq":{},"t_ms":0.0,"event":"ran","frame":0,"node":"m","loops":["n"],"iter":[{k}],"out":{{"m":{m:?}}}}}"#, 2 + 2 * k));
        lines.push(format!(
            r#"{{"seq":{},"t_ms":0.0,"event":"ran","frame":0,"node":"done","loops":["n"],"iter":[{k}],"out":{{"done":{}}}}}"#,
            3 + 2 * k,
            k == 2
        ));
    }
    lines.push(r#"{"seq":8,"t_ms":0.0,"event":"ran","frame":0,"node":"n","out":{"n":3.0}}"#.to_owned());
    lines.push(r#"{"seq":9,"t_ms":0.0,"event":"end","status":"ok"}"#.to_owned());
    let text = lines.join("\n") + "\n";
    let mut reader = labcraft_trace::Reader::new(labcraft_diagram::expected(drawing), labcraft_trace::ReadLimits::default());
    reader.feed(text.as_bytes());
    let trace = Arc::new(reader.finish());
    assert_eq!(trace.ignored, 0);
    let overlay = labcraft_diagram::values(drawing, &trace, &labcraft_diagram::Judged::default(), &labcraft_diagram::Choice::default());
    (Arc::new(overlay), trace)
}

/// A frame with these events, at 100 % from the corner of the drawing, the host showing `shown`: what the canvas painted,
/// the iteration it asks for and what its gestures ask for.
fn frame_shown(
    ctx: &egui::Context,
    canvas: &mut Canvas,
    time: f64,
    events: Vec<egui::Event>,
    shown: &Shown,
) -> (Vec<ClippedShape>, Option<(String, u64)>, Vec<Intent>) {
    let mut raw = input(time);
    raw.events = events;
    run_frame(ctx, canvas, raw, shown)
}

/// A frame of this input, the host showing `shown`.
fn run_frame(ctx: &egui::Context, canvas: &mut Canvas, raw: RawInput, shown: &Shown) -> (Vec<ClippedShape>, Option<(String, u64)>, Vec<Intent>) {
    let mut iteration = None;
    let mut intents = Vec::new();
    let mut output = ctx.run_ui(raw, |ui| {
        let response = canvas.show(ui, Theme::Light, shown);
        iteration = response.iteration;
        intents = response.intents;
    });
    let shapes = std::mem::take(&mut output.shapes);
    output.drop_without_applying_deltas();
    (shapes, iteration, intents)
}

/// A frame with these events, at 100 % from the corner of the drawing: what the canvas painted and the iteration it asks for.
fn frame_with(ctx: &egui::Context, canvas: &mut Canvas, time: f64, events: Vec<egui::Event>) -> (Vec<ClippedShape>, Option<(String, u64)>) {
    let (shapes, iteration, _) = frame_shown(ctx, canvas, time, events, &Shown::default());
    (shapes, iteration)
}

/// A press and a release of the secondary button at `at`, over two frames from `time`: the menu there.
fn right_click(ctx: &egui::Context, canvas: &mut Canvas, at: Pos2, time: f64) {
    let button = |pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Secondary, pressed, modifiers: egui::Modifiers::NONE };
    frame_with(ctx, canvas, time, vec![egui::Event::PointerMoved(at), button(true)]);
    frame_with(ctx, canvas, time + 0.05, vec![button(false)]);
}

/// A press and a release of the primary button at `at`, with `modifiers`, over two frames from `time`, the host showing
/// `shown`: the iteration and what the gestures ask for.
fn click_with(
    ctx: &egui::Context,
    canvas: &mut Canvas,
    at: Pos2,
    time: f64,
    modifiers: egui::Modifiers,
    shown: &Shown,
) -> (Option<(String, u64)>, Vec<Intent>) {
    // egui reads the modifiers that the input says, not those of the event.
    let frame_at = |canvas: &mut Canvas, time: f64, pressed: bool| {
        let mut raw = input(time);
        raw.events = vec![
            egui::Event::ModifiersChanged(modifiers),
            egui::Event::PointerMoved(at),
            egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers },
        ];
        run_frame(ctx, canvas, raw, shown)
    };
    let (_, first, mut intents) = frame_at(canvas, time, true);
    let (_, second, more) = frame_at(canvas, time + 0.05, false);
    intents.extend(more);
    let mut raw = input(time + 0.1);
    raw.events = vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)];
    intents.extend(run_frame(ctx, canvas, raw, shown).2);
    (first.or(second), intents)
}

/// The setting "click on a terminal" on `wire`, for the tests of what comes once a wire by clicks is started: one click
/// starts it. How it starts by default is in `click_selects`.
fn on_wire() -> Shown {
    Shown { click_terminal: ClickTerminal::Wire, ..Shown::default() }
}

/// A click at `at`, over two frames, from `time`: what the second asks for.
fn click(ctx: &egui::Context, canvas: &mut Canvas, at: Pos2, time: f64) -> Option<(String, u64)> {
    click_with(ctx, canvas, at, time, egui::Modifiers::NONE, &Shown::default()).0
}

fn middle((left, top, right, bottom): (i64, i64, i64, i64)) -> Pos2 {
    Pos2::new((left + right) as f32 / 200.0, (top + bottom) as f32 / 200.0)
}

fn key(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
    egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
}

/// The centre of a node, in units, at 100 % from the corner of the drawing.
fn centre_of(drawing: &Drawing, name: &str) -> Pos2 {
    let placed = drawing.placed.iter().find(|placed| placed.name == name).unwrap();
    Pos2::new((placed.x + placed.width / 2) as f32 / 100.0, (placed.y + placed.height / 2) as f32 / 100.0)
}

/// The names of wires, without their arms.
fn names(wires: &[WireName]) -> Vec<&str> {
    wires.iter().map(|wire| wire.wire.as_str()).collect()
}

fn selecting(nodes: &[&str], wires: &[WireName], terminals: &[&str]) -> Intent {
    Intent::Select(Selection {
        nodes: nodes.iter().map(|name| (*name).to_owned()).collect(),
        wires: wires.to_vec(),
        terminals: terminals.iter().map(|name| (*name).to_owned()).collect(),
    })
}

fn showing(intent: &Intent) -> Shown {
    let Intent::Select(selection) = intent else { panic!("a selection expected, got {intent:?}") };
    Shown { selection: selection.clone(), ..Shown::default() }
}

#[test]
fn a_selector_steps_its_iterations_and_a_click_asks_for_a_selection_that_the_host_shows() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(COUNT, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let (overlay, trace) = run_of_count(&drawn);
    canvas.set_values(Some(overlay.clone()), Some((trace, labcraft_diagram::Choice::default())));
    frame_with(&ctx, &mut canvas, 0.0, Vec::new());
    let (shapes, _) = frame_with(&ctx, &mut canvas, 0.1, Vec::new());
    let selector = overlay.selectors.first().unwrap().clone();
    assert_eq!((selector.count, selector.shown), (3, 2));
    assert!(texts(&shapes).iter().any(|text| text == "3/3"), "{:?}", texts(&shapes));
    // Back from the last: the second, from 0; forward from the last: nothing.
    assert_eq!(click(&ctx, &mut canvas, middle(selector.back), 0.2), Some((selector.key.clone(), 1)));
    // Until the values of the second come, a step goes from it.
    assert_eq!(click(&ctx, &mut canvas, middle(selector.forward), 0.3), Some((selector.key.clone(), 2)));
    // The values of the last come back: forward from it asks nothing, and a click on a selector selects nothing.
    canvas.set_values(Some(overlay.clone()), Some((run_of_count(&drawn).1, labcraft_diagram::Choice::default())));
    let (iteration, intents) = click_with(&ctx, &mut canvas, middle(selector.forward), 0.4, egui::Modifiers::NONE, &Shown::default());
    assert_eq!((iteration, intents), (None, Vec::new()));
    // A click on `done` asks for it; the host shows it, and its input `m`, 3 at the last iteration, shows once more than
    // its bubble alone.
    let at = centre_of(&drawn, "done");
    let away = Pos2::new(1.0, 550.0);
    let (unselected, _) = frame_with(&ctx, &mut canvas, 0.6, vec![egui::Event::PointerMoved(away)]);
    let (_, intents) = click_with(&ctx, &mut canvas, at, 0.8, egui::Modifiers::NONE, &Shown::default());
    assert_eq!(intents, vec![selecting(&["done"], &[], &[])]);
    let selected = showing(&intents[0]);
    let (painted, _, _) = frame_shown(&ctx, &mut canvas, 1.0, vec![egui::Event::PointerMoved(away)], &selected);
    let threes = |shapes: &[ClippedShape]| texts(shapes).iter().filter(|text| *text == "3").count();
    assert_eq!(threes(&painted), threes(&unselected) + 1, "{:?}", texts(&painted));
    // The click gave the canvas the focus: Escape goes up one level, to the loop that holds `done`.
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.2, vec![key(egui::Key::Escape, egui::Modifiers::NONE)], &selected);
    assert_eq!(intents, vec![selecting(&["n"], &[], &[])]);
    // A click on the wire `m` asks for each of its wires, and pins its values over the 3 iterations while the host shows
    // it selected: a curve from 1 to 3, by hand.
    let m = drawn.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "m")).unwrap();
    let wire = drawn.groups[m].wire.as_ref().unwrap();
    assert_eq!(names(&wire.named), ["m -> done.a", "m -> n.next.i"], "`m` also reaches `next i`, named `n.next.i` (commands.md 9.2)");
    // On its trunk: on a branch of its own, a click asks for that branch (notation 2.5).
    let on_wire = branch_click::trunk_of(wire);
    let (before, _) = frame_with(&ctx, &mut canvas, 1.4, vec![egui::Event::PointerMoved(away)]);
    assert!(!texts(&before).iter().any(|text| text == "3 iterations"));
    let (_, intents) = click_with(&ctx, &mut canvas, on_wire, 1.6, egui::Modifiers::NONE, &Shown::default());
    assert_eq!(intents, vec![selecting(&[], &wire.named, &[])]);
    let selected = showing(&intents[0]);
    let (pinned, _, _) = frame_shown(&ctx, &mut canvas, 1.8, vec![egui::Event::PointerMoved(away)], &selected);
    let painted = texts(&pinned);
    assert!(["1", "3", "3 iterations"].iter().all(|wanted| painted.iter().any(|text| text == wanted)), "{painted:?}");
    // Escape at the top selects nothing, and the values are pinned no more.
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 2.0, vec![key(egui::Key::Escape, egui::Modifiers::NONE)], &selected);
    assert_eq!(intents, vec![selecting(&[], &[], &[])]);
    let (unpinned, _, _) = frame_shown(&ctx, &mut canvas, 2.2, vec![egui::Event::PointerMoved(away)], &Shown::default());
    assert!(!texts(&unpinned).iter().any(|text| text == "3 iterations"));
}

/// Three nodes in a row and two inputs: what a click, Shift, a rectangle and the keys select.
const ROW: &str =
    "labcraft 1\n\nuse core\n\nfn main(x: f64, k: f64) -> (y: f64) {\n    a = core.mul(x, k)\n    b = core.add(a, 1.0)\n    y = core.neg(b)\n}\n";

#[test]
fn a_click_shift_a_rectangle_and_the_keys_ask_for_their_selections() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(ROW, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    frame_with(&ctx, &mut canvas, 0.0, Vec::new());
    let none = Shown::default();
    // A click on `a`, then Shift and a click on `b`: both; Ctrl and a click on `a` again: `b` alone.
    let (_, intents) = click_with(&ctx, &mut canvas, centre_of(&drawn, "a"), 0.2, egui::Modifiers::NONE, &none);
    assert_eq!(intents, vec![selecting(&["a"], &[], &[])]);
    let a = showing(&intents[0]);
    let (_, intents) = click_with(&ctx, &mut canvas, centre_of(&drawn, "b"), 0.4, egui::Modifiers::SHIFT, &a);
    assert_eq!(intents, vec![selecting(&["a", "b"], &[], &[])]);
    let both = showing(&intents[0]);
    let (_, intents) = click_with(&ctx, &mut canvas, centre_of(&drawn, "a"), 0.6, egui::Modifiers::COMMAND, &both);
    assert_eq!(intents, vec![selecting(&["b"], &[], &[])]);
    // A click on the empty canvas selects nothing.
    let (_, intents) = click_with(&ctx, &mut canvas, Pos2::new(1.0, 550.0), 0.8, egui::Modifiers::NONE, &both);
    assert_eq!(intents, vec![selecting(&[], &[], &[])]);
    // A click on the terminal of the input `k`.
    let k = drawn.hints.iter().find(|hint| hint.selects.as_deref() == Some("input k")).unwrap();
    let on_k = Pos2::new((k.x + k.width / 2) as f32 / 100.0, (k.y + k.height / 2) as f32 / 100.0);
    let (_, intents) = click_with(&ctx, &mut canvas, on_k, 1.0, egui::Modifiers::NONE, &none);
    assert_eq!(intents, vec![selecting(&[], &[], &["input k"])]);
    // A rectangle from the empty corner over `a` and `b`, not `y`: the two of them.
    let (b, y) = (drawn.placed.iter().find(|p| p.name == "b").unwrap(), drawn.placed.iter().find(|p| p.name == "y").unwrap());
    assert!(b.x + b.width < y.x, "`y` is right of `b`");
    let corner = Pos2::new(1.0, 1.0);
    let end = Pos2::new((b.x + b.width / 2) as f32 / 100.0, 540.0);
    let pointer =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    frame_shown(&ctx, &mut canvas, 1.2, vec![egui::Event::PointerMoved(corner), pointer(corner, true)], &none);
    frame_shown(&ctx, &mut canvas, 1.3, vec![egui::Event::PointerMoved(corner + Vec2::new(40.0, 40.0))], &none);
    frame_shown(&ctx, &mut canvas, 1.4, vec![egui::Event::PointerMoved(end)], &none);
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.5, vec![egui::Event::PointerMoved(end), pointer(end, false)], &none);
    assert_eq!(intents, vec![selecting(&["a", "b"], &[], &[])]);
    // The keys, with the focus that the press gave: Tab from `a` to `b`, then to `y`, then to the output; the arrow Left
    // from `b` to `a`.
    let a = showing(&selecting(&["a"], &[], &[]));
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.6, vec![key(egui::Key::Tab, egui::Modifiers::NONE)], &a);
    assert_eq!(intents, vec![selecting(&["b"], &[], &[])]);
    let y = showing(&selecting(&["y"], &[], &[]));
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.7, vec![key(egui::Key::Tab, egui::Modifiers::NONE)], &y);
    assert_eq!(intents, vec![selecting(&[], &[], &["output y"])]);
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.8, vec![key(egui::Key::Tab, egui::Modifiers::SHIFT)], &a);
    assert_eq!(intents, vec![selecting(&[], &[], &["input k"])], "before `a`: the inputs, in the order of the text");
    let b = showing(&selecting(&["b"], &[], &[]));
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.9, vec![key(egui::Key::ArrowLeft, egui::Modifiers::NONE)], &b);
    assert_eq!(intents, vec![selecting(&["a"], &[], &[])]);
    // What feeds `b` and what it feeds; every node; one level then all.
    assert_eq!(canvas.step_selection(Step::Upstream { every: false }, &b).unwrap().nodes, ["a", "b"]);
    assert_eq!(canvas.step_selection(Step::Downstream { every: false }, &a).unwrap().nodes, ["a", "b"]);
    assert_eq!(canvas.step_selection(Step::Downstream { every: true }, &a).unwrap().nodes, ["a", "b", "y"]);
    assert_eq!(canvas.step_selection(Step::All, &none).unwrap().nodes, ["a", "b", "y"]);
    // From a wire: what feeds it is the node it leaves, what it feeds the node it reaches.
    let wire = drawn.groups.iter().find_map(|group| group.wire.as_ref().filter(|wire| wire.value == "a")).unwrap();
    let on_a = showing(&selecting(&[], &wire.named, &[]));
    assert_eq!(canvas.step_selection(Step::Upstream { every: false }, &on_a).unwrap().nodes, ["a"]);
    assert_eq!(canvas.step_selection(Step::Downstream { every: false }, &on_a).unwrap().nodes, ["b"]);
}

/// Two nodes close together: `a` leaves `mul` and enters `add` a few units further.
const CHAIN: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n";

/// The values of a run of `main` over `drawing`, from its input `x` and the outputs of its nodes, each named after its
/// value, all `f64`.
fn run_of(drawing: &Drawing, x: f64, outputs: &[(&str, f64)]) -> Arc<Overlay> {
    let types: Vec<String> = outputs.iter().map(|(name, _)| format!("\"{name}\":\"f64\"")).collect();
    let mut lines = vec![
        r#"{"schema":"labcraft-trace/1","run":"r1","function":"main","mode":"deterministic","files":[]}"#.to_owned(),
        format!(
            r#"{{"seq":1,"t_ms":0.0,"event":"call","frame":0,"function":"main","in":[{{"name":"x","type":"f64","value":{x:?}}}],"types":{{{}}}}}"#,
            types.join(",")
        ),
    ];
    for (index, (name, value)) in outputs.iter().enumerate() {
        lines.push(format!(r#"{{"seq":{},"t_ms":0.0,"event":"ran","frame":0,"node":"{name}","out":{{"{name}":{value:?}}}}}"#, index + 2));
    }
    lines.push(format!(r#"{{"seq":{},"t_ms":0.0,"event":"end","status":"ok"}}"#, outputs.len() + 2));
    let text = lines.join("\n") + "\n";
    let mut reader = labcraft_trace::Reader::new(labcraft_diagram::expected(drawing), labcraft_trace::ReadLimits::default());
    reader.feed(text.as_bytes());
    let read = reader.finish();
    assert_eq!(read.ignored, 0);
    Arc::new(labcraft_diagram::values(drawing, &read, &labcraft_diagram::Judged::default(), &labcraft_diagram::Choice::default()))
}

/// The box of a bubble, and of each value at the inputs of a node with the group of its wire, in units.
fn boxes(drawing: &Drawing, overlay: &Overlay, wire: &str, node: usize) -> (Rect, Vec<(usize, Rect)>) {
    let bubble = overlay.bubbles.iter().find(|bubble| bubble.wire == wire).unwrap();
    let rect = |(l, t, r, b): (i64, i64, i64, i64)| Rect::from_min_max(Pos2::new(l as f32, t as f32) / 100.0, Pos2::new(r as f32, b as f32) / 100.0);
    let inputs = labcraft_diagram::input_boxes(drawing, overlay, node).into_iter().map(|(group, area)| (group, rect(area))).collect();
    (crate::boxed(&bubble.layer.shapes).unwrap(), inputs)
}

/// Where each text `text` is painted.
fn painted_at(shapes: &[ClippedShape], text: &str) -> Vec<Pos2> {
    shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Painted::Text(shape) if shape.galley.job.text == text => Some(shape.pos),
            _ => None,
        })
        .collect()
}

/// A click in the middle of a placed node, then a frame with the pointer away: what it paints.
fn select_and_paint(ctx: &egui::Context, canvas: &mut Canvas, drawing: &Drawing, node: usize, time: f64) -> Vec<ClippedShape> {
    let selection = Selection { nodes: vec![drawing.placed[node].name.clone()], ..Selection::default() };
    let shown = Shown { selection, ..Shown::default() };
    frame_shown(ctx, canvas, time, vec![egui::Event::PointerMoved(Pos2::new(1.0, 550.0))], &shown).0
}

/// A node selected shows the value at its input; the bubble of the same wire that it covers, the same value, is not
/// drawn (notation 6.1; decision of the owner, 2026-11-13).
#[test]
fn the_value_at_an_input_hides_the_bubble_of_its_wire_that_it_covers() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(CHAIN, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    // By hand: `x` 1.25, `a` 2.5, `y` 3.5.
    let overlay = run_of(&drawn, 1.25, &[("a", 2.5), ("y", 3.5)]);
    canvas.set_values(Some(overlay.clone()), None);
    let add = drawn.placed.iter().position(|placed| placed.key.ends_with('y')).unwrap();
    // The case holds: the value at the input of `add` covers the bubble of `a`, its own wire.
    let (bubble, inputs) = boxes(&drawn, &overlay, "a", add);
    let a = drawn.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "a")).unwrap();
    assert!(inputs.iter().any(|(group, input)| *group == a && crate::overlaps(input, &bubble)), "{inputs:?} {bubble:?}");
    frame_with(&ctx, &mut canvas, 0.0, Vec::new());
    let (unselected, _) = frame_with(&ctx, &mut canvas, 0.2, vec![egui::Event::PointerMoved(Pos2::new(1.0, 550.0))]);
    let in_bubble = painted_at(&unselected, "2.5");
    assert_eq!(in_bubble.len(), 1, "{:?}", texts(&unselected));
    // Selected: one `2.5` still, and no longer where the bubble wrote it: at the input.
    let at_input = painted_at(&select_and_paint(&ctx, &mut canvas, &drawn, add, 0.4), "2.5");
    assert_eq!(at_input.len(), 1, "the value at the input in place of the bubble");
    assert_ne!(at_input, in_bubble, "the bubble hidden, not the value at the input");
}

/// The bubble of another wire stays, though a value at an input covers it: it gives another value.
const CROSSED: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.mul(x, 2.0)\n    b = core.add(a, 1.0)\n    \
                       c = core.add(b, 1.0)\n    y = core.add(c, a)\n    z = core.mul(a, 2.0)\n}\n";

#[test]
fn the_bubble_of_another_wire_stays_under_a_value_at_an_input() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = stacked(CROSSED);
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    // By hand: `x` 10.125, `a` 20.25, `b` 21.25, `c` 22.25, `y` 42.5, `z` 40.5.
    let overlay = run_of(&drawn, 10.125, &[("a", 20.25), ("b", 21.25), ("c", 22.25), ("y", 42.5), ("z", 40.5)]);
    canvas.set_values(Some(overlay.clone()), None);
    // A node whose values at its inputs cover the bubble of `z`, which none of them carries.
    let z = drawn.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "z")).unwrap();
    let node = (0..drawn.placed.len())
        .find(|&node| {
            let (bubble, inputs) = boxes(&drawn, &overlay, "z", node);
            inputs.iter().any(|(group, input)| *group != z && crate::overlaps(input, &bubble))
        })
        .expect("the case holds: a value at an input covers the bubble of `z`");
    frame_with(&ctx, &mut canvas, 0.0, Vec::new());
    let selected = select_and_paint(&ctx, &mut canvas, &drawn, node, 0.2);
    assert_eq!(painted_at(&selected, "40.5").len(), 1, "{:?}", texts(&selected));
}

/// A turn of the wheel by `delta`, in points.
fn wheel(delta: Vec2) -> egui::Event {
    egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    }
}

/// The wheel turned up over a selector steps back, and never scrolls the canvas; down from the last, nothing.
#[test]
fn the_wheel_over_a_selector_steps_its_iterations_and_does_not_scroll() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(COUNT, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let (overlay, trace) = run_of_count(&drawn);
    canvas.set_values(Some(overlay.clone()), Some((trace, labcraft_diagram::Choice::default())));
    let selector = overlay.selectors.first().unwrap().clone();
    let at = middle(selector.number);
    let turn = |canvas: &mut Canvas, y: f32, from: f64| {
        let mut asked = Vec::new();
        let (_, first) = frame_with(&ctx, canvas, from, vec![egui::Event::PointerMoved(at), wheel(Vec2::new(0.0, y))]);
        asked.extend(first);
        // The smoothing of the wheel spreads it over the frames that follow.
        for frame in 1..40 {
            let (_, next) = frame_with(&ctx, canvas, from + f64::from(frame) * 0.02, vec![egui::Event::PointerMoved(at)]);
            asked.extend(next);
        }
        asked
    };
    frame_with(&ctx, &mut canvas, 0.0, vec![egui::Event::PointerMoved(at)]);
    let before = canvas.viewport();
    assert!(turn(&mut canvas, -60.0, 0.1).is_empty(), "down from the last: nothing");
    let back = turn(&mut canvas, 60.0, 2.0);
    assert_eq!(back.first(), Some(&(selector.key.clone(), 1)), "{back:?}");
    assert_eq!(canvas.viewport(), before, "the canvas did not scroll");
}

/// A number typed into the selector replaces the one shown: the field opens empty, `5` then Enter asks for the fifth.
#[test]
fn a_number_typed_into_a_selector_chooses_that_iteration() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(COUNT, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let (overlay, trace) = run_of_count(&drawn);
    canvas.set_values(Some(overlay.clone()), Some((trace, labcraft_diagram::Choice::default())));
    frame_with(&ctx, &mut canvas, 0.0, Vec::new());
    let selector = overlay.selectors.first().unwrap().clone();
    assert_eq!(click(&ctx, &mut canvas, middle(selector.number), 0.1), None, "the field opens");
    frame_with(&ctx, &mut canvas, 0.2, Vec::new());
    let (_, typed) = frame_with(&ctx, &mut canvas, 0.3, vec![egui::Event::Text("2".to_owned())]);
    assert_eq!(typed, None);
    let enter = egui::Event::Key { key: egui::Key::Enter, physical_key: None, pressed: true, repeat: false, modifiers: egui::Modifiers::NONE };
    let (_, asked) = frame_with(&ctx, &mut canvas, 0.4, vec![enter]);
    assert_eq!(asked, Some((selector.key.clone(), 1)), "the second, from 0");
}

/// A list of 1,000 iterations opens on the one shown, here the 901st, counted from 1 (notation 6.1).
#[test]
fn a_list_of_values_opens_on_the_iteration_shown() {
    let ctx = context();
    let values = (0..1_000u64).map(|iteration| labcraft_diagram::Sample { iteration, value: Some((format!("v{iteration}"), None)) }).collect();
    let series = labcraft_diagram::Series { key: "n".to_owned(), count: 1_000, shown: 900, values, curve: false, unit: String::new() };
    let mut painted = Vec::new();
    for time in [0.0, 0.1] {
        let mut output = ctx.run_ui(input(time), |ui| {
            crate::series::show(ui, "n", &series, Theme::Light, None, false);
        });
        painted = texts(&std::mem::take(&mut output.shapes));
        output.drop_without_applying_deltas();
    }
    assert!(painted.iter().any(|text| text.contains("901  v900")), "{painted:?}");
    assert!(!painted.iter().any(|text| text.contains("  1  v0")), "{painted:?}");
}

/// The curve follows the paint of a number wire in a real drawing in both colour modes.
#[test]
fn a_series_curve_gets_its_paint_from_a_real_number_wire() {
    let plain = drawing(ARMS, &ViewState::default());
    let coloured =
        drawing(ARMS, &ViewState { appearance: labcraft_diagram::Appearance { by_type: true, ..Default::default() }, ..ViewState::default() });
    let group = plain.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "a")).expect("number wire a");

    assert_eq!(crate::series::wire_token(&plain, group), Some("wire.data"));
    assert_eq!(crate::series::wire_token(&coloured, group), Some("type.number"));
}

/// A frame input already shows its name at the terminal, so its wire need not draw a label of its own.
#[test]
fn a_series_curve_uses_the_type_colour_of_an_unlabelled_input_wire() {
    let source = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    y = core.add(x, 1.0)
}
";
    for (by_type, expected) in [(true, Some("type.number")), (false, Some("wire.data"))] {
        let view = ViewState { appearance: labcraft_diagram::Appearance { by_type, ..Default::default() }, ..ViewState::default() };
        let drawing = drawing(source, &view);
        let group = drawing.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "x")).expect("input wire x");
        assert!(!drawing.groups[group].shapes.iter().any(|shape| matches!(shape, labcraft_diagram::Shape::Text { .. })));
        assert_eq!(crate::series::wire_token(&drawing, group), expected);
    }
}

/// A zoom that the host moves counts as moving, as a gesture's (11.3): the frame asks for the one where it settles, and
/// its texts are laid out again there. A zoom set, or a pan, does not.
#[test]
fn a_zoom_moved_by_the_host_settles_as_a_gesture() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(ARMS, &ViewState::default()), false);
    // The scroll bars that always show ask for no frame of their fade.
    let shown = Shown { scroll_bars_always: true, ..Shown::default() };
    let repaint_after = |time: f64, canvas: &mut Canvas| {
        let output = ctx.run_ui(input(time), |ui| {
            canvas.show(ui, Theme::Light, &shown);
        });
        let delay = output.viewport_output.get(&egui::ViewportId::ROOT).map(|viewport| viewport.repaint_delay);
        output.drop_without_applying_deltas();
        delay
    };
    canvas.set_viewport(1.0, Vec2::ZERO);
    // The fonts, the first frames.
    for time in [0.0, 0.1, 0.2] {
        repaint_after(time, &mut canvas);
    }
    // The frame after a change, which may ask for one more at once.
    let after = |time: f64, canvas: &mut Canvas| {
        repaint_after(time, canvas);
        repaint_after(time + 0.05, canvas).unwrap_or_default()
    };
    let never = std::time::Duration::from_secs(3600);
    canvas.set_viewport(0.9, Vec2::ZERO);
    let set = after(1.0, &mut canvas);
    assert!(set > never, "{set:?}");
    canvas.move_viewport(0.8, Vec2::new(10.0, 0.0));
    let moved = after(2.0, &mut canvas);
    assert!(moved > std::time::Duration::ZERO && moved <= std::time::Duration::from_millis(70), "{moved:?}");
    // Settled, then panned only.
    after(2.5, &mut canvas);
    canvas.move_viewport(0.8, Vec2::new(20.0, 0.0));
    let panned = after(3.0, &mut canvas);
    assert!(panned > never, "{panned:?}");
    assert_eq!(canvas.viewport(), (0.8, Vec2::new(20.0, 0.0)));
}

/// The zoom that a project keeps is one that was chosen, by a gesture or asked: a canvas that fits keeps none.
#[test]
fn a_zoom_is_kept_when_it_was_chosen() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(ARMS, &ViewState::default()), false);
    assert_eq!(canvas.zoom_to_keep(), None);
    frame_with(&ctx, &mut canvas, 0.0, Vec::new());
    assert_eq!(canvas.zoom_to_keep(), Some(None));
    let fitted = canvas.viewport().0;
    let over = egui::Event::PointerMoved(Pos2::new(100.0, 100.0));
    frame_with(&ctx, &mut canvas, 0.1, vec![over]);
    frame_with(&ctx, &mut canvas, 0.2, vec![egui::Event::Zoom(0.5)]);
    assert_eq!(canvas.zoom_to_keep(), Some(Some(fitted * 0.5)));
    canvas.fit();
    assert_eq!(canvas.zoom_to_keep(), None);
    frame_with(&ctx, &mut canvas, 0.3, Vec::new());
    assert_eq!(canvas.zoom_to_keep(), Some(None));
    canvas.zoom_to(2.0);
    assert_eq!(canvas.zoom_to_keep(), None);
    frame_with(&ctx, &mut canvas, 0.4, Vec::new());
    assert_eq!(canvas.zoom_to_keep(), Some(Some(2.0)));
}

/// `a` is read three times; the line between `a` and `y` has no name.
const UNNAMED: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.mul(x, 2.0)\n    _ = core.add(a, 1.0)\n    \
                       y = core.neg(a)\n    z = core.mul(a, 3.0)\n}\n";

#[test]
fn a_node_with_no_name_is_named_by_its_line_and_a_click_on_a_wire_asks_for_each_of_its_wires() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(UNNAMED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    frame_with(&ctx, &mut canvas, 0.0, Vec::new());
    // The line `_ = …`, line 7 of the text by hand, has no name: a command names it `@7` (commands.md 9.2).
    assert_eq!(drawn.placed.iter().filter(|placed| placed.name == "@7").count(), 1);
    // The focus from a click on `a`, then Tab: that node, in the order of the text.
    let (_, intents) = click_with(&ctx, &mut canvas, centre_of(&drawn, "a"), 0.2, egui::Modifiers::NONE, &Shown::default());
    let a = showing(&intents[0]);
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.4, vec![key(egui::Key::Tab, egui::Modifiers::NONE)], &a);
    assert_eq!(intents, vec![selecting(&["@7"], &[], &[])]);
    // The wire `a`, read three times: its three wires, as a command names each (commands.md 9.2).
    let group = drawn.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "a")).unwrap();
    let wire = drawn.groups[group].wire.as_ref().unwrap();
    assert_eq!(names(&wire.named), ["a -> @7.a", "a -> y.x", "a -> z.a"], "by hand: `add(a, b)`, `neg(x)`, `mul(a, b)`");
    // The middle of its longest segment, away from the terminals, whose click starts a wire (notation 2.7).
    let path = &wire.readers[0].1;
    let (a, b) = path.windows(2).map(|pair| (pair[0], pair[1])).max_by_key(|(a, b)| (b.0 - a.0).abs() + (b.1 - a.1).abs()).unwrap();
    let on_wire = Pos2::new((a.0 + b.0) as f32 / 200.0, (a.1 + b.1) as f32 / 200.0);
    let (_, intents) = click_with(&ctx, &mut canvas, on_wire, 0.6, egui::Modifiers::NONE, &Shown::default());
    assert_eq!(intents, vec![selecting(&[], &wire.named, &[])]);
}

#[test]
fn with_the_setting_a_drag_on_the_empty_canvas_pans_and_shift_with_it_selects() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(ROW, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let pans = Shown { drag_pans: true, ..Shown::default() };
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &pans);
    let drag = |canvas: &mut Canvas, time: f64, modifiers: egui::Modifiers| {
        let (from, to) = (Pos2::new(1.0, 1.0), Pos2::new(1200.0, 540.0));
        let button = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers };
        let mut intents = Vec::new();
        let steps = [
            vec![egui::Event::ModifiersChanged(modifiers), egui::Event::PointerMoved(from), button(from, true)],
            vec![egui::Event::PointerMoved(from + Vec2::new(40.0, 40.0))],
            vec![egui::Event::PointerMoved(to)],
            vec![egui::Event::PointerMoved(to), button(to, false)],
            vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)],
        ];
        for (at, events) in steps.into_iter().enumerate() {
            intents.extend(frame_shown(&ctx, canvas, time + at as f64 * 0.1, events, &pans).2);
        }
        intents
    };
    // A plain drag pans, and selects nothing.
    let before = canvas.viewport().1;
    assert_eq!(drag(&mut canvas, 0.2, egui::Modifiers::NONE), Vec::new());
    assert_ne!(canvas.viewport().1, before, "the drag panned");
    // A drag from a node does not pan: only the empty canvas does (notation 2.6).
    canvas.set_viewport(1.0, Vec2::ZERO);
    let on_b = centre_of(&drawn, "b");
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    for (at, events) in [
        vec![egui::Event::PointerMoved(on_b), button(on_b, true)],
        vec![egui::Event::PointerMoved(on_b + Vec2::new(40.0, 40.0))],
        vec![egui::Event::PointerMoved(on_b + Vec2::new(80.0, 80.0)), button(on_b + Vec2::new(80.0, 80.0), false)],
    ]
    .into_iter()
    .enumerate()
    {
        frame_shown(&ctx, &mut canvas, 0.6 + at as f64 * 0.1, events, &pans);
    }
    assert_eq!(canvas.viewport().1, Vec2::ZERO, "a drag from a node never pans");
    // It moves the node instead: the move asked for is put back, as when the host says it failed.
    canvas.cancel_move();
    // Shift and a drag: a rectangle, over the three nodes, from where the drawing is now.
    canvas.set_viewport(1.0, Vec2::ZERO);
    assert_eq!(drag(&mut canvas, 1.0, egui::Modifiers::SHIFT), vec![selecting(&["a", "b", "y"], &[], &[])]);
}

/// A drag of the primary button from `from` to `to` over frames from `time`, the host showing `shown`: what it asks for.
fn drag_with(ctx: &egui::Context, canvas: &mut Canvas, (from, to): (Pos2, Pos2), time: f64, shown: &Shown) -> Vec<Intent> {
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let mut intents = Vec::new();
    let steps = [
        vec![egui::Event::PointerMoved(from), button(from, true)],
        vec![egui::Event::PointerMoved(from + (to - from) / 2.0)],
        vec![egui::Event::PointerMoved(to)],
        vec![egui::Event::PointerMoved(to), button(to, false)],
    ];
    for (at, events) in steps.into_iter().enumerate() {
        intents.extend(frame_shown(ctx, canvas, time + at as f64 * 0.1, events, shown).2);
    }
    intents
}

fn moving_of(nodes: &[&str], by: (i64, i64)) -> Intent {
    Intent::Move { nodes: nodes.iter().map(|name| (*name).to_owned()).collect(), by }
}

#[test]
fn a_drag_on_a_node_selects_it_and_asks_to_move_it_by_whole_steps_of_the_grid() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(ROW, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    // 43 across and 21 down, at 100 %: 40 and 24, the nearest steps of 8 (notation 2.6). `b`, placed automatically, is on
    // the grid of its frame both ways (notation 2.2, #327): it stays on it.
    let on_b = centre_of(&drawn, "b");
    let intents = drag_with(&ctx, &mut canvas, (on_b, on_b + Vec2::new(43.0, 21.0)), 0.2, &none);
    assert_eq!(intents, vec![selecting(&["b"], &[], &[]), moving_of(&["b"], (40, 24))]);
    // The canvas keeps `b` where it went until the new drawing comes; a failure puts it back.
    canvas.cancel_move();
    // A drag from a node of the selection moves the selection of its frame.
    let both = showing(&selecting(&["a", "b"], &[], &[]));
    let on_a = centre_of(&drawn, "a");
    let intents = drag_with(&ctx, &mut canvas, (on_a, on_a + Vec2::new(-16.0, 64.0)), 1.0, &both);
    assert_eq!(intents, vec![moving_of(&["a", "b"], (-16, 64))]);
    canvas.cancel_move();
    // Back where it started, it asks for nothing.
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let back = on_a + Vec2::new(2.0, -3.0);
    let mut intents = Vec::new();
    for (at, events) in [
        vec![egui::Event::PointerMoved(on_a), button(on_a, true)],
        vec![egui::Event::PointerMoved(on_a + Vec2::new(40.0, 0.0))],
        vec![egui::Event::PointerMoved(back), button(back, false)],
    ]
    .into_iter()
    .enumerate()
    {
        intents.extend(frame_shown(&ctx, &mut canvas, 2.0 + at as f64 * 0.1, events, &both).2);
    }
    assert_eq!(intents, Vec::new());
}

#[test]
fn escape_cancels_a_drag() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(ROW, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let b = showing(&selecting(&["b"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &b);
    let on_b = centre_of(&drawn, "b");
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let far = on_b + Vec2::new(80.0, 0.0);
    let mut intents = Vec::new();
    for (at, events) in [
        vec![egui::Event::PointerMoved(on_b), button(on_b, true)],
        vec![egui::Event::PointerMoved(on_b + Vec2::new(40.0, 0.0))],
        vec![egui::Event::PointerMoved(far), key(egui::Key::Escape, egui::Modifiers::NONE)],
        vec![egui::Event::PointerMoved(far), button(far, false)],
    ]
    .into_iter()
    .enumerate()
    {
        intents.extend(frame_shown(&ctx, &mut canvas, 0.2 + at as f64 * 0.1, events, &b).2);
    }
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Move { .. })), "{intents:?}");
}

/// A drag whose drop routes another wire of the body otherwise draws that wire on its new route meanwhile (#707);
/// Escape leaves every wire as the drawing draws it, and nothing is written.
#[test]
fn escape_after_a_drag_that_routes_another_wire_leaves_the_drawing() {
    // `p` reads `s` and feeds `y`. Moved 16 right, the drop routes another wire of the body otherwise: the preview tests
    // of `diagram` hold that drag against the drop.
    let text = "labcraft 1\n\nuse core\n\nfn main(a: f64, b: f64) -> (y: f64, w: f64) {\n    s = core.add(a, b)\n    p = core.mul(s, 2.0)\n    \
                q = core.sub(s, a)\n    y = core.add(p, q)\n    z = core.mul(b, 3.0)\n    w = core.add(z, 1.0)\n}\n";
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(text, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let p = showing(&selecting(&["p"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &p);
    let on_p = centre_of(&drawn, "p");
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let far = on_p + Vec2::new(16.0, 0.0);
    let mut intents = Vec::new();
    for (at, events) in [
        vec![egui::Event::PointerMoved(on_p), button(on_p, true)],
        vec![egui::Event::PointerMoved(on_p + Vec2::new(8.0, 0.0))],
        vec![egui::Event::PointerMoved(far)],
    ]
    .into_iter()
    .enumerate()
    {
        intents.extend(frame_shown(&ctx, &mut canvas, 0.2 + at as f64 * 0.1, events, &p).2);
    }
    let moving = canvas.moving.as_ref().expect("a drag");
    let other = moving.preview.others.first().map(|(group, _)| *group);
    assert!(other.is_some_and(|group| moving.rerouted(group).is_some()), "no other wire drawn otherwise during the drag, by {:?}", moving.by);
    // Over a frame that it would enter, or onto the terminal of a constant, the others keep their routes.
    let moving = canvas.moving.as_mut().expect("a drag");
    moving.homing = true;
    assert!(other.is_some_and(|group| moving.rerouted(group).is_none()));
    moving.homing = false;
    for (at, events) in [
        vec![egui::Event::PointerMoved(far), key(egui::Key::Escape, egui::Modifiers::NONE)],
        vec![egui::Event::PointerMoved(far), button(far, false)],
    ]
    .into_iter()
    .enumerate()
    {
        intents.extend(frame_shown(&ctx, &mut canvas, 0.6 + at as f64 * 0.1, events, &p).2);
    }
    assert!(canvas.moving.is_none(), "the drag goes on after Escape");
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Move { .. })), "{intents:?}");
}

#[test]
fn a_run_of_ctrl_and_the_arrows_is_one_move() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(ROW, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let b = showing(&selecting(&["b"], &[], &[]));
    // The focus comes with a click.
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &b);
    click_with(&ctx, &mut canvas, centre_of(&drawn, "b"), 0.1, egui::Modifiers::NONE, &b);
    let ctrl = egui::Modifiers::COMMAND;
    let ctrl_shift = egui::Modifiers { shift: true, ..egui::Modifiers::COMMAND };
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.5, vec![key(egui::Key::ArrowRight, ctrl)], &b);
    assert_eq!(intents, Vec::new(), "a run asks for nothing while it goes on");
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.9, vec![key(egui::Key::ArrowDown, ctrl_shift)], &b);
    assert_eq!(intents, Vec::new());
    // A second after the last press, the run is one move: 8 right, 64 down.
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.5, Vec::new(), &b);
    assert_eq!(intents, Vec::new());
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.95, Vec::new(), &b);
    assert_eq!(intents, vec![moving_of(&["b"], (8, 64))]);
    canvas.cancel_move();
    // Another key ends a run at once, and so does the host before a key of its own.
    frame_shown(&ctx, &mut canvas, 3.0, vec![key(egui::Key::ArrowLeft, ctrl)], &b);
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 3.1, vec![key(egui::Key::Tab, egui::Modifiers::NONE)], &b);
    assert_eq!(intents.first(), Some(&moving_of(&["b"], (-8, 0))));
    canvas.cancel_move();
    frame_shown(&ctx, &mut canvas, 4.0, vec![key(egui::Key::ArrowUp, ctrl)], &b);
    assert_eq!(canvas.end_run(), Some(moving_of(&["b"], (0, -8))));
    assert_eq!(canvas.end_run(), None);
}

/// Ctrl and an arrow during a drag of the selection does the same whichever node of it the drag holds, though the drag
/// puts that node first (#327): the nodes are the same, in any order. Worked by hand: 16 dragged, then 8 more by the key,
/// which takes the move over.
#[test]
fn a_key_during_a_drag_does_the_same_from_any_node_of_the_selection() {
    let run = |held: &str| {
        let ctx = context();
        install_fonts(&ctx);
        let mut canvas = Canvas::new();
        let drawn = drawing(ROW, &ViewState::default());
        canvas.set_drawing(drawn.clone(), false);
        canvas.set_viewport(1.0, Vec2::ZERO);
        let both = showing(&selecting(&["a", "b"], &[], &[]));
        frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &both);
        let on = centre_of(&drawn, held);
        let button =
            |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let to = on + Vec2::new(16.0, 0.0);
        let mut intents = Vec::new();
        for (at, events) in [
            vec![egui::Event::PointerMoved(on), button(on, true)],
            vec![egui::Event::PointerMoved(to)],
            vec![key(egui::Key::ArrowRight, egui::Modifiers::COMMAND)],
            vec![egui::Event::PointerMoved(to), button(to, false)],
        ]
        .into_iter()
        .enumerate()
        {
            intents.extend(frame_shown(&ctx, &mut canvas, 0.1 + at as f64 * 0.1, events, &both).2);
        }
        intents.extend(canvas.end_run());
        // The nodes of the move, in any order, and how far.
        intents
            .into_iter()
            .map(|intent| match intent {
                Intent::Move { mut nodes, by } => {
                    nodes.sort();
                    Intent::Move { nodes, by }
                }
                other => other,
            })
            .collect::<Vec<Intent>>()
    };
    // From `a`: 16 dragged, then 8 more by the key, which takes the move over; the nodes are on the grid.
    assert_eq!(run("a"), vec![moving_of(&["a", "b"], (24, 0))]);
    assert_eq!(run("b"), run("a"));
}

/// `b` fixed by the file.
const FIXED: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, k: f64) -> (y: f64) {\n    a = core.mul(x, k)\n    b = core.add(a, 1.0)\n    y = core.neg(b)\n}\n\nlayout {\n    node b at (400, 200)\n}\n";

#[test]
fn a_fixed_node_shows_its_pin_under_the_setting() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(FIXED, &ViewState::default());
    assert!(drawn.placed.iter().any(|placed| placed.name == "b" && placed.at == Some((40_000, 20_000))));
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let lines = |shapes: &[ClippedShape]| shapes.iter().filter(|shape| matches!(shape.shape, egui::Shape::Path(_))).count();
    let marked = Shown { mark_fixed: true, ..Shown::default() };
    let (with, _, _) = frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &marked);
    let (without, _, _) = frame_shown(&ctx, &mut canvas, 0.1, Vec::new(), &Shown::default());
    assert!(lines(&with) > lines(&without), "the pin is drawn with the setting only");
    assert_eq!(
        crate::pins::tooltip(&drawn, drawn.placed.iter().position(|placed| placed.name == "b").unwrap()),
        "Position fixed (`node b at (400, 200)` in `layout`). Right-click › Arrange"
    );
}

#[test]
fn the_nodes_moved_do_not_glide_to_the_new_drawing() {
    let before = drawing(ROW, &ViewState::default());
    let b = before.placed.iter().position(|placed| placed.name == "b").unwrap();
    let (x, y) = (before.placed[b].x, before.placed[b].y);
    // The drawing after the move, its node where the move put it: 40 right of where it was.
    let mut after = (*before).clone();
    after.placed[b].x = x + 4_000;
    after.placed[b].y = y;
    let glide = crate::view::Glide::after_move(&before, &after, &[b], (4_000, 0), labcraft_diagram::shift_between(&before, &after));
    assert!(glide.is_none(), "nothing glides: the node is where the drag left it");
    assert!(crate::view::Glide::between(&before, &after).is_some());
}

/// A loop whose frame grows to the left for the node dropped there stays where it is, with what is in it: nothing glides
/// (#887).
#[test]
fn a_loop_whose_frame_grows_to_the_left_does_not_glide() {
    let main = |x: i64| {
        format!(
            "labcraft 1\n\nuse core\n\nfn main(n: i64, gain: f64) -> (o: f64) {{\n    o = for i in 0..n, carry s = 0.0 {{\n        \
             a = core.mul(s, gain)\n        next s = core.add(a, 2)\n    }}\n}}\n\nlayout {{\n    node a at ({x}, 80)\n    \
             node o at (160, 40)\n}}\n"
        )
    };
    let (before, after) = (drawing(&main(96), &ViewState::default()), drawing(&main(-72), &ViewState::default()));
    let find = |drawing: &Drawing, name: &str| drawing.placed.iter().position(|placed| placed.name == name).unwrap();
    assert!(after.placed[find(&after, "o")].back > 0);
    let shift = labcraft_diagram::shift_between(&before, &after);
    if let Some(glide) = crate::view::Glide::after_move(&before, &after, &[find(&before, "a")], (-16_800, 0), shift) {
        assert_eq!([glide.from()[find(&after, "o")], glide.from()[find(&after, "a")]], [Vec2::ZERO; 2]);
    }
}

#[test]
fn a_drawing_that_comes_during_a_drag_keeps_it() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(ROW, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let b = showing(&selecting(&["b"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &b);
    let on_b = centre_of(&drawn, "b");
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let to = on_b + Vec2::new(48.0, 0.0);
    frame_shown(&ctx, &mut canvas, 0.1, vec![egui::Event::PointerMoved(on_b), button(on_b, true)], &b);
    frame_shown(&ctx, &mut canvas, 0.2, vec![egui::Event::PointerMoved(on_b + Vec2::new(24.0, 0.0))], &b);
    // Another file changed: a new drawing of the same function, its nodes where they were.
    canvas.set_drawing(Arc::new((*drawn).clone()), true);
    frame_shown(&ctx, &mut canvas, 0.3, vec![egui::Event::PointerMoved(to)], &b);
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.4, vec![egui::Event::PointerMoved(to), button(to, false)], &b);
    assert_eq!(intents, vec![moving_of(&["b"], (48, 0))]);
}

/// A node that the file puts off the grid of 8 of its frame comes back to it when it is dragged or moved by the keys
/// (notation 2.4, #327). Worked by hand: `b` at (43, 76) dragged by 8 across goes to (51, 76), whose nearest line of
/// the grid is (48, 80): a move by (5, 4), the one that `node.move` writes. Ctrl and the right arrow ask for the same.
#[test]
fn a_node_off_the_grid_lands_on_it_when_moved() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(&FIXED.replace("node b at (400, 200)", "node b at (43, 76)"), &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let b = showing(&selecting(&["b"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &b);
    let on_b = centre_of(&drawn, "b");
    let intents = drag_with(&ctx, &mut canvas, (on_b, on_b + Vec2::new(9.0, 2.0)), 0.2, &b);
    assert_eq!(intents, vec![moving_of(&["b"], (5, 4))]);
    canvas.cancel_move();
    click_with(&ctx, &mut canvas, on_b, 1.0, egui::Modifiers::NONE, &b);
    frame_shown(&ctx, &mut canvas, 1.5, vec![key(egui::Key::ArrowRight, egui::Modifiers::COMMAND)], &b);
    assert_eq!(canvas.end_run(), Some(moving_of(&["b"], (5, 4))));
}

/// Two nodes in a row, a value of another family beside them: the wiring of notation 2.4 to 2.6.
const WIRED: &str =
    "labcraft 1\n\nuse core\n\nfn main(x: f64, flag: bool) -> (y: f64) {\n    a = core.add(x, 1.0)\n    b = core.mul(a, 2.0)\n    y = b\n}\n";

/// The centre of the port that a command names `name`, an input or an output, in units at 100 % from the corner.
fn port_of(drawing: &Drawing, name: &str, input: bool) -> Pos2 {
    let port = drawing.ports.iter().find(|port| port.name == name && port.input == input).unwrap_or_else(|| panic!("no port {name}"));
    Pos2::new(port.x as f32, port.y as f32) / 100.0
}

fn wiring_of(from: &str, to: &str, replace: bool) -> Intent {
    Intent::Wire {
        from: from.to_owned(),
        to: to.to_owned(),
        arm: None,
        replace,
        accept_mismatch: false,
        routes: Vec::new(),
        branch: false,
        through: Vec::new(),
        open: None,
    }
}

/// A drag of the primary button from `from` to `to`, with `modifiers` held, over frames from `time`: what it asks for.
fn drag_holding(
    ctx: &egui::Context,
    canvas: &mut Canvas,
    (from, to): (Pos2, Pos2),
    time: f64,
    modifiers: egui::Modifiers,
    shown: &Shown,
) -> Vec<Intent> {
    let button = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers };
    let held = egui::Event::ModifiersChanged(modifiers);
    let mut intents = Vec::new();
    let steps = [
        vec![held.clone(), egui::Event::PointerMoved(from), button(from, true)],
        vec![held.clone(), egui::Event::PointerMoved(from + (to - from) / 2.0)],
        vec![held.clone(), egui::Event::PointerMoved(to)],
        vec![held, egui::Event::PointerMoved(to), button(to, false)],
    ];
    for (at, events) in steps.into_iter().enumerate() {
        intents.extend(frame_shown(ctx, canvas, time + at as f64 * 0.1, events, shown).2);
    }
    intents.extend(frame_shown(ctx, canvas, time + 0.5, vec![egui::Event::ModifiersChanged(egui::Modifiers::NONE)], shown).2);
    intents
}

/// A drag of the primary button from `from` to `to`, Alt pressed before the drop, over frames from `time`.
fn drag_then_alt(ctx: &egui::Context, canvas: &mut Canvas, (from, to): (Pos2, Pos2), time: f64, shown: &Shown) -> Vec<Intent> {
    let button = |at, pressed, modifiers| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers };
    let none = egui::Modifiers::NONE;
    let mut intents = Vec::new();
    let steps = [
        vec![egui::Event::PointerMoved(from), button(from, true, none)],
        vec![egui::Event::PointerMoved(from + (to - from) / 2.0)],
        vec![egui::Event::ModifiersChanged(egui::Modifiers::ALT), egui::Event::PointerMoved(to)],
        vec![egui::Event::ModifiersChanged(egui::Modifiers::ALT), egui::Event::PointerMoved(to), button(to, false, egui::Modifiers::ALT)],
        vec![egui::Event::ModifiersChanged(none)],
    ];
    for (at, events) in steps.into_iter().enumerate() {
        intents.extend(frame_shown(ctx, canvas, time + at as f64 * 0.1, events, shown).2);
    }
    intents
}

/// A drag from an output to an input asks for `wire.connect`, `replace` when the input holds something; from an input,
/// back to an output; a drop near the input snaps to it (notation 2.5, 2.6).
#[test]
fn a_wire_dragged_from_a_terminal_to_one_that_takes_it_asks_to_connect_them() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    // To the constant `2.0` of `b`, which the wire replaces; dropped 5 units off it, it snaps.
    let (from, to) = (port_of(&drawn, "a", false), port_of(&drawn, "b.b", true));
    let intents = drag_with(&ctx, &mut canvas, (from, to + Vec2::new(5.0, 3.0)), 0.2, &none);
    assert_eq!(intents, vec![wiring_of("a", "b.b", true)]);
    canvas.cancel_wire();
    // From the input `a.b` back to the input `x` of the function.
    let intents = drag_with(&ctx, &mut canvas, (port_of(&drawn, "a.b", true), port_of(&drawn, "x", false)), 1.0, &none);
    assert_eq!(intents, vec![wiring_of("x", "a.b", true)]);
    canvas.cancel_wire();
    // To the output `y` of the function, which `b` gives already: it replaces that wire.
    let intents = drag_with(&ctx, &mut canvas, (from, port_of(&drawn, "output y", true)), 2.0, &none);
    assert_eq!(intents, vec![wiring_of("a", "output y", true)]);
}

/// A wire that the input would refuse writes nothing, and says why (notation 2.5): a value of another family, a cycle,
/// an input that holds something while "replace only with Alt" is on and Alt is up; dropped on the empty canvas, it asks
/// for quick insertion (notation 2.6).
#[test]
fn a_wire_that_the_input_refuses_writes_nothing_and_says_why() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let said = |intents: Vec<Intent>| match intents.as_slice() {
        [Intent::Say(text)] => text.to_string(),
        other => panic!("a reason expected, got {other:?}"),
    };
    // `core.mul` takes numbers (spec A.1): from its input back to `flag`.
    let text = said(drag_with(&ctx, &mut canvas, (port_of(&drawn, "b.b", true), port_of(&drawn, "flag", false)), 0.2, &none));
    assert_eq!(text, "`bool` where `a number` is expected");
    // `b` reads `a`: a wire from `b` back into `a` closes a cycle.
    let text = said(drag_with(&ctx, &mut canvas, (port_of(&drawn, "b", false), port_of(&drawn, "a.b", true)), 1.0, &none));
    assert!(text.contains("cycle"), "{text}");
    // With "replace only with Alt", the constant stays unless Alt is down.
    let alt = Shown { replace_with_alt: true, ..Shown::default() };
    let (from, to) = (port_of(&drawn, "a", false), port_of(&drawn, "b.b", true));
    let text = said(drag_with(&ctx, &mut canvas, (from, to), 2.0, &alt));
    assert_eq!(text, "`b` already holds `2.0`: hold Alt to replace it");
    // Alt read at the drop: held when the drag starts, it would move the terminal (notation 2.4).
    let intents = drag_then_alt(&ctx, &mut canvas, (from, to), 3.0, &alt);
    assert_eq!(intents, vec![wiring_of("a", "b.b", true)]);
    canvas.cancel_wire();
    // With "accept it", a wire of the wrong type is written.
    let accept = Shown { accept_mismatch: true, ..Shown::default() };
    let intents = drag_with(&ctx, &mut canvas, (to, port_of(&drawn, "flag", false)), 4.0, &accept);
    assert_eq!(
        intents,
        vec![Intent::Wire {
            from: "flag".to_owned(),
            to: "b.b".to_owned(),
            arm: None,
            replace: true,
            accept_mismatch: true,
            routes: Vec::new(),
            branch: false,
            through: Vec::new(),
            open: None
        }]
    );
    canvas.cancel_wire();
    // On the empty canvas, far from every terminal.
    let intents = drag_with(&ctx, &mut canvas, (from, from + Vec2::new(0.0, 160.0)), 5.0, &none);
    assert!(
        matches!(intents.as_slice(), [Intent::QuickInsert(quick)] if matches!(&**quick, Quick { source: Source::Terminal { name, replace: false, .. }, at: Some(_), .. } if name == "a")),
        "{intents:?}"
    );
}

/// Ctrl and a drag on a wired input takes the end of its wire to another input: the old wire goes, the new one comes, in
/// one batch (notation 2.6).
#[test]
fn ctrl_and_a_drag_on_a_wired_input_takes_its_wire_to_another_input() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let ends = (port_of(&drawn, "b.a", true), port_of(&drawn, "b.b", true));
    let intents = drag_holding(&ctx, &mut canvas, ends, 0.2, egui::Modifiers::COMMAND, &none);
    assert_eq!(
        intents,
        vec![Intent::Rewire {
            disconnect: vec![("a -> b.a".to_owned(), None)],
            connect: vec![("a".to_owned(), "b.b".to_owned(), true, false, None)]
        }]
    );
}

/// Enter on a node goes to its terminals, the inputs first; W starts a wire from the one in focus, Tab goes through the
/// terminals that would take it, in the order of the text, and Enter wires it (notation 2.6).
#[test]
fn the_keyboard_draws_a_wire_from_a_terminal() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let b = showing(&selecting(&["b"], &[], &[]));
    // The focus comes with a click on `b`.
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &b);
    click_with(&ctx, &mut canvas, centre_of(&drawn, "b"), 0.05, egui::Modifiers::NONE, &b);
    frame_shown(&ctx, &mut canvas, 0.2, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &b);
    assert_eq!(canvas.port_focus(), Some(("b.a".to_owned(), true)));
    frame_shown(&ctx, &mut canvas, 0.3, vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)], &b);
    assert_eq!(canvas.port_focus(), Some(("b.b".to_owned(), true)));
    // W: the wire starts at the first output that takes it, `a`; Tab goes to the input `x` of the function, past `flag`,
    // a bool, and `b`, which would close a cycle.
    assert!(canvas.start_wire(&b));
    frame_shown(&ctx, &mut canvas, 0.4, vec![key(egui::Key::Tab, egui::Modifiers::NONE)], &b);
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.5, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &b);
    assert_eq!(intents, vec![wiring_of("x", "b.b", true)]);
}

/// The terminal in focus belongs to the node selected: another selection takes the focus away, and Space on a terminal
/// asks for quick insertion (notation 2.6). Alt and a drag on a terminal of the frame of the function move it along its
/// edge; "accept it" from a wired input replaces what it holds.
#[test]
fn the_focus_of_a_terminal_follows_the_selection_and_alt_and_a_drag_on_the_frame_moves_it() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let b = showing(&selecting(&["b"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &b);
    click_with(&ctx, &mut canvas, centre_of(&drawn, "b"), 0.05, egui::Modifiers::NONE, &b);
    frame_shown(&ctx, &mut canvas, 0.2, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &b);
    assert_eq!(canvas.port_focus(), Some(("b.a".to_owned(), true)));
    // Space is a key of the host (`ide.quick_insert`), which asks the canvas.
    let quick = canvas.quick_insert(&b, true, None);
    assert!(matches!(&quick, Some(Quick { source: Source::Terminal { name, .. }, .. }) if name == "b.a"), "{quick:?}");
    let a = showing(&selecting(&["a"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 0.4, Vec::new(), &a);
    assert_eq!(canvas.port_focus(), None);
    // From `x`, a terminal of the frame, Alt and a drag move it along its edge, up by 48 to the place on the grid of 8
    // nearest there, from the origin of the frame (notation 2.4, spec 11). `flag` is below it: that place is free. A plain
    // drag from there draws a wire (#380, tests/gestures.rs); one on its square slides it (tests/function_edge.rs).
    let x = port_of(&drawn, "x", false);
    let origin = drawn.bodies[0].origin.1 as f32 / 100.0;
    let intents = drag_holding(&ctx, &mut canvas, (x, x - Vec2::new(0.0, 48.0)), 1.0, egui::Modifiers::ALT, &a);
    let expected = ((x.y - origin - 48.0) / 8.0).round() as i64 * 8;
    assert_eq!(intents, vec![Intent::MoveTerminal { terminal: "input x".to_owned(), y: expected }]);
    // From the input `b.b`, which holds `2.0`, back to `flag`, a bool, with "accept it": written, replacing the constant.
    let accept = Shown { accept_mismatch: true, ..Shown::default() };
    let intents = drag_with(&ctx, &mut canvas, (port_of(&drawn, "b.b", true), port_of(&drawn, "flag", false)), 2.0, &accept);
    assert_eq!(
        intents,
        vec![Intent::Wire {
            from: "flag".to_owned(),
            to: "b.b".to_owned(),
            arm: None,
            replace: true,
            accept_mismatch: true,
            routes: Vec::new(),
            branch: false,
            through: Vec::new(),
            open: None
        }]
    );
}

/// A drawing that comes while a wire is drawn keeps it, from its terminal found again (as a drag of nodes); Enter on a
/// wired output selects its wire, its whole value (notation 2.6).
#[test]
fn a_drawing_that_comes_while_a_wire_is_drawn_keeps_it() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let (from, to) = (port_of(&drawn, "a", false), port_of(&drawn, "b.b", true));
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let mut intents = Vec::new();
    intents.extend(frame_shown(&ctx, &mut canvas, 0.1, vec![egui::Event::PointerMoved(from), button(from, true)], &none).2);
    intents.extend(frame_shown(&ctx, &mut canvas, 0.2, vec![egui::Event::PointerMoved(from + (to - from) / 2.0)], &none).2);
    canvas.set_drawing(drawing(WIRED, &ViewState::default()), true);
    intents.extend(frame_shown(&ctx, &mut canvas, 0.3, vec![egui::Event::PointerMoved(to)], &none).2);
    intents.extend(frame_shown(&ctx, &mut canvas, 0.4, vec![egui::Event::PointerMoved(to), button(to, false)], &none).2);
    assert_eq!(intents, vec![wiring_of("a", "b.b", true)]);
    canvas.cancel_wire();
    // The output of `a` in focus: Enter selects its wire.
    let a = showing(&selecting(&["a"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 1.0, Vec::new(), &a);
    click_with(&ctx, &mut canvas, centre_of(&drawn, "a"), 1.05, egui::Modifiers::NONE, &a);
    frame_shown(&ctx, &mut canvas, 1.2, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &a);
    frame_shown(&ctx, &mut canvas, 1.3, vec![key(egui::Key::ArrowRight, egui::Modifiers::NONE)], &a);
    assert_eq!(canvas.port_focus(), Some(("a".to_owned(), false)));
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.4, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &a);
    assert!(matches!(intents.as_slice(), [Intent::Select(selection)] if selection.wires.contains(&WireName::new("a -> b.a"))), "{intents:?}");
}

/// Notation 2.6: Delete on an input in focus takes away its wire, also one that reads an output of the function bound by a
/// second name (`n = x`), named as `wire.disconnect` takes it (commands.md 9.2).
#[test]
fn delete_on_an_input_that_reads_an_output_names_its_wire() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (n: f64, z: f64) {\n    n = x\n    z = core.add(n, 1.0)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let (_, mut canvas) = canvas_of(&drawn);
    canvas.port_focus = drawn.ports.iter().position(|port| port.input && port.name == "z.a");
    assert_eq!(canvas.wires_of_terminal(None), [WireName::new("n -> z.a")]);
}

/// Notation 2.5: a function goes into the wire `x -> n` that the file routes, whose value is `x`, of `f64[mV]`, also beside a
/// reader of the output `n`, which the same wire reaches under that name.
#[test]
fn a_routed_wire_to_an_output_takes_a_function_beside_a_reader_of_that_output() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64[mV]) -> (n: f64[V], z: f64[V]) {\n    n = x\n    z = core.add(n, 1 V)\n}\n\n\
                layout {\n    wire x -> n via (100, 40)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let reaches_n = |group: &labcraft_diagram::Group| group.wire.as_ref().is_some_and(|wire| wire.to.iter().any(|to| to == "fn.n"));
    let group = drawn.groups.iter().position(reaches_n).unwrap();
    assert_eq!(insertion::Wanted::of_wire(&drawn, group).map(|wanted| wanted.text), Some("f64[mV]".to_owned()));
}

/// The drawing of `main` of this signature and this body, which may read a `Limits`.
fn drawn_with_limits(signature: &str, body: &str) -> Arc<Drawing> {
    let main = format!("labcraft 1\n\nuse core\n\nfn main{signature} {{\n{body}}}\n");
    let limits = "labcraft 1\n\ntype Limits = struct { low: f64, high: f64 }\n";
    drawing_of(&[("main.lcf", &main), ("Limits.lct", limits)], &ViewState::default())
}

/// The terminal where the wires of `value` start, by its index.
fn start_of(drawn: &Drawing, value: &str) -> Option<usize> {
    drawn.ports.iter().position(|port| !port.input && !port.notch && port.value == value)
}

/// Notation 2.6: Delete on a terminal takes away every wire that starts there, whatever name each reader uses, named as
/// `wire.disconnect` takes them (commands.md 9.2): an input of the function, an output of a node, a carry. One value is one wire (notation 4):
/// its readers in a structure are taken too, however deep, but not those of another value that the structure gives the same name (R-3).
#[test]
fn delete_on_a_terminal_names_the_wires_of_every_name_of_its_value() {
    let in_a_loop = "    z = loop carry c = x {\n        k = c\n        t = core.add(k, 1.0)\n        u = core.mul(t, k)\n        next c = u\n        \
                     until true\n    }\n";
    let inside = "    z = loop carry c = 0.0 {\n        t = core.add(c, x)\n        next c = t\n        until true\n    }\n";
    let nested = "    m = x\n    w = core.abs(x)\n    z = loop carry c = 0.0 {\n        k = m\n        t = core.add(c, k)\n        \
                  u = loop carry d = 0.0 {\n            v = core.add(d, m)\n            next d = v\n            until true\n        }\n        \
                  r = core.add(t, u)\n        next c = r\n        until true\n    }\n";
    let fields = "    m = s.high\n    z = loop carry c = 0.0 {\n        t = core.add(c, s.low)\n        u = core.add(t, m)\n        next c = u\n        \
                  until true\n    }\n";
    let hidden = "    w = core.abs(x)\n    z = loop carry x = 0.0 {\n        t = core.add(x, 1.0)\n        next x = t\n        until true\n    }\n";
    let rows: [(&str, &str, &str, &[&str]); 12] = [
        ("(x: f64) -> (z: f64)", "    z = core.add(x, 1.0)\n", "x", &["x -> z.a"]),
        ("(x: f64) -> (z: f64)", "    m = x\n    z = core.add(m, 1.0)\n", "x", &["m -> z.a"]),
        ("(x: f64) -> (w: f64, z: f64)", "    m = x\n    w = core.abs(x)\n    z = core.add(m, 1.0)\n", "x", &["m -> z.a", "x -> w.x"]),
        ("(x: f64) -> (z: f64)", "    m = x\n    n = x\n    z = core.add(m, n)\n", "x", &["m -> z.a", "n -> z.b"]),
        ("(s: Limits) -> (z: f64)", "    m = s.low\n    z = core.add(m, s.high)\n", "s", &["m -> z.a", "s -> z.b"]),
        ("(x: f64) -> (z: f64)", "    a = core.abs(x)\n    m = a\n    z = core.add(m, 1.0)\n", "a", &["m -> z.a"]),
        ("(x: f64) -> (z: f64)", in_a_loop, "c", &["k -> t.a", "k -> u.b"]),
        ("(x: f64) -> (z: f64)", inside, "x", &["x -> t.b"]),
        ("(x: f64) -> (w: f64, z: f64)", nested, "x", &["k -> t.b", "m -> v.b", "x -> w.x"]),
        ("(s: Limits) -> (z: f64)", fields, "s", &["m -> u.b", "s -> t.b"]),
        ("(x: f64) -> (w: f64, z: f64)", hidden, "x", &["x -> w.x"]),
        (
            "(x: f64, v: f64, on: bool) -> (y: f64)",
            "    y = match on {\n        true => yield x\n        false => yield v\n    }\n",
            "x",
            &["x -> y"],
        ),
    ];
    for (signature, body, value, expected) in rows {
        let drawn = drawn_with_limits(signature, body);
        let (_, mut canvas) = canvas_of(&drawn);
        canvas.port_focus = start_of(&drawn, value);
        let mut named = canvas.wires_of_terminal(None);
        named.sort();
        assert_eq!(named, expected.iter().map(|wire| WireName::new(*wire)).collect::<Vec<_>>(), "{value} of\n{body}");
    }
    // In tabs, where the arms share the place of the notch (notation 5.2), each arm that reads it counts.
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (y: f64) {\n    y = match on {\n        true => {\n            t = core.abs(x)\n            yield t\n        }\n        false => yield x\n    }\n}\n";
    for tabs in [false, true] {
        let drawn = drawing(text, &ViewState { tabs, ..ViewState::default() });
        let (_, mut canvas) = canvas_of(&drawn);
        canvas.port_focus = start_of(&drawn, "x");
        let mut named = canvas.wires_of_terminal(None);
        named.sort();
        assert_eq!(named, ["x -> t.x", "x -> y"].map(WireName::new), "tabs: {tabs}");
    }
}

/// Notation 2.6: Delete on a notch has nothing to remove. The `for` has the notch `s.low`, which `m` names; the wire of `m` outside, to
/// `z`, is not that of the notch.
#[test]
fn delete_on_the_notch_of_a_field_names_no_wire() {
    let body = "    m = s.low\n    y = for x in xs {\n        t = core.add(x, m)\n        collect t\n    }\n    z = core.abs(m)\n";
    let drawn = drawn_with_limits("(s: Limits, xs: [f64]) -> (y: [f64], z: f64)", body);
    let (_, mut canvas) = canvas_of(&drawn);
    canvas.port_focus = drawn.ports.iter().position(|port| port.notch && port.name == "s.low");
    assert!(canvas.port_focus.is_some(), "no notch `s.low`");
    assert_eq!(canvas.wires_of_terminal(None), []);
}

/// An output that only a second name reads is wired: its menu does not offer to make an output of the function from it (notation 2.6),
/// and a branch of its wire starts there, the value that a command then names (2.5).
#[test]
fn an_output_that_a_second_name_reads_is_the_start_of_its_wire() {
    let drawn = drawn_with_limits("(x: f64) -> (z: f64)", "    a = core.abs(x)\n    m = a\n    z = core.add(m, 1.0)\n");
    let at = start_of(&drawn, "a").unwrap();
    assert_eq!(crate::signature::makeable(&drawn, at), None);
    let reaches_z = |group: &labcraft_diagram::Group| group.wire.as_ref().is_some_and(|wire| wire.to.iter().any(|to| to == "z.a"));
    let group = drawn.groups.iter().position(reaches_z).unwrap();
    assert_eq!(wiring::source_of_group(&drawn, group), Some(at));
}

/// The path of the first reader of the wire of `value`, in hundredths, and the origin of its frame.
fn path_of(drawing: &Drawing, value: &str) -> (Vec<(i64, i64)>, (i64, i64)) {
    let wire = drawing.groups.iter().find_map(|group| group.wire.as_ref().filter(|wire| wire.value == value)).unwrap();
    (wire.readers[0].1.clone(), drawing.bodies[wire.body].origin)
}

fn units_of((x, y): (i64, i64)) -> Pos2 {
    Pos2::new(x as f32 / 100.0, y as f32 / 100.0)
}

/// `x` read by its second name `m` alone, outside and inside a loop, beside another input `v` and an input left open, `w.a`.
fn read_by_a_second_name() -> Arc<Drawing> {
    let body = "    m = x\n    z = core.add(m, 1.0)\n    w = core.add(?, v)\n    y = loop carry c = 0.0 {\n        t = core.add(c, m)\n        \
                next c = t\n        until true\n    }\n";
    drawn_with_limits("(x: f64, v: f64) -> (z: f64, w: f64, y: f64)", body)
}

fn input_named(drawn: &Drawing, name: &str) -> usize {
    drawn.ports.iter().position(|port| port.input && port.name == name).unwrap()
}

/// Notation 2.5, "The ghost of an insertion": a function goes into a wire whatever name its reader gives the value, here an `f64`.
#[test]
fn a_function_goes_into_a_wire_that_a_second_name_alone_reads() {
    let drawn = read_by_a_second_name();
    for reader in ["z.a", "t.b"] {
        let reaches = |group: &labcraft_diagram::Group| group.wire.as_ref().is_some_and(|wire| wire.to.iter().any(|to| to == reader));
        let group = drawn.groups.iter().position(reaches).unwrap();
        assert_eq!(insertion::Wanted::of_wire(&drawn, group).map(|wanted| wanted.text), Some("f64".to_owned()), "{reader}");
    }
}

/// Notation 2.6: Ctrl and a drag on a wired input takes the end of its wire to another terminal, also when it reads a second name.
#[test]
fn ctrl_and_a_drag_takes_the_wire_of_an_input_that_reads_a_second_name() {
    let drawn = read_by_a_second_name();
    for reader in ["z.a", "t.b"] {
        let taken = wiring::Wiring::taking(&drawn, input_named(&drawn, reader), Pos2::ZERO);
        let intent = taken.and_then(|wire| wire.intent(&drawn, input_named(&drawn, "w.a"), true, false, Vec::new()));
        let expected = Intent::Rewire {
            disconnect: vec![(format!("m -> {reader}"), None)],
            connect: vec![("x".to_owned(), "w.a".to_owned(), true, false, None)],
        };
        assert_eq!(intent, Some(expected), "{reader}");
    }
}

/// A `last` whose name another node has takes a new wire by its line, on line 9, as `wire.connect` names it (commands.md 9.2). The wire that
/// is there is named by the output of the loop, or by that line when its value goes into the other node too: Delete, and Ctrl and a drag, take
/// that one alone (notation 2.6).
#[test]
fn a_last_named_by_its_line_keeps_the_name_of_its_wire() {
    for (read, wire) in [("k", "x -> v"), ("x", "x -> @9")] {
        let body = format!(
            "    r = match c {{\n        true => {{\n            v = loop {{\n                last x\n                until c\n            }}\n            \
             yield v\n        }}\n        false => {{\n            v = core.abs({read})\n            yield v\n        }}\n    }}\n    y = r\n    \
             w = core.add(?, x)\n"
        );
        let drawn = drawn_with_limits("(c: bool, x: f64, k: f64) -> (y: f64, w: f64)", &body);
        let last = input_named(&drawn, "@9");
        let (_, mut canvas) = canvas_of(&drawn);
        canvas.port_focus = Some(last);
        assert_eq!(canvas.wires_of_terminal(None), [WireName::new(wire)]);
        let taken = wiring::Wiring::taking(&drawn, last, Pos2::ZERO);
        let moved = taken.and_then(|wire| wire.intent(&drawn, input_named(&drawn, "w.a"), true, false, Vec::new()));
        let expected =
            Intent::Rewire { disconnect: vec![(wire.to_owned(), None)], connect: vec![("x".to_owned(), "w.a".to_owned(), true, false, None)] };
        assert_eq!(moved, Some(expected));
        let drawn_wire = wiring::Wiring::new(&drawn, start_of(&drawn, "k").unwrap(), Pos2::ZERO, wiring::State::Dragging);
        assert_eq!(drawn_wire.and_then(|wire| wire.intent(&drawn, last, true, false, Vec::new())), Some(wiring_of("k", "@9", true)));
    }
}

/// Notation 2.6: on an output, Ctrl and a drag takes every wire of that value, so that its readers read another output, also those that
/// read it by a second name.
#[test]
fn ctrl_and_a_drag_takes_the_readers_of_a_second_name() {
    let drawn = read_by_a_second_name();
    let taken = wiring::Wiring::taking(&drawn, start_of(&drawn, "x").unwrap(), Pos2::ZERO);
    let intent = taken.and_then(|wires| wires.intent(&drawn, start_of(&drawn, "v").unwrap(), true, false, Vec::new()));
    let Some(Intent::Rewire { disconnect, mut connect }) = intent else { panic!("{intent:?}") };
    connect.sort();
    let read = |reader: &str| ("v".to_owned(), reader.to_owned(), true, false, None);
    assert_eq!((disconnect, connect), (Vec::new(), vec![read("t.b"), read("z.a")]));
}

/// A line that takes a field (`k = s.low`) gives a value that no wire from `s` gives: Ctrl and a drag leaves its reader.
#[test]
fn ctrl_and_a_drag_leaves_what_reads_a_field_by_the_name_of_a_line() {
    let drawn = drawn_with_limits("(s: Limits) -> (z: f64)", "    k = s.low\n    z = core.add(k, 1.0)\n");
    assert!(wiring::Wiring::taking(&drawn, input_named(&drawn, "z.a"), Pos2::ZERO).is_none());
    assert!(wiring::Wiring::taking(&drawn, start_of(&drawn, "s").unwrap(), Pos2::ZERO).is_none());
}

/// A drag on a segment moves it across, on the grid of 8 of its frame, and the drop asks for `wire.route` with the
/// points that give that route: a jog 16 from each terminal it leaves (notation 2.4, 2.6).
#[test]
fn a_drag_on_a_segment_routes_the_wire() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = stacked(CHAIN);
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let (path, (ox, oy)) = path_of(&drawn, "a");
    // `a` rises in the channel to `y`: its last segment, into `y`, moves.
    assert_eq!(path.len(), 4, "{path:?}");
    let (p1, p2, p3) = (path[1], path[2], path[3]);
    let on = units_of(((p2.0 + p3.0) / 2, p2.1));
    let intents = drag_with(&ctx, &mut canvas, (on, on + Vec2::new(5.0, 21.0)), 0.2, &none);
    // Down by 21, to the nearest line of the grid of 8 that starts at the origin of the frame; the vertical before it
    // stretches, and the segment jogs 16 before `y`, which it reaches at its height.
    let moved = oy + ((p2.1 + 2_100 - oy) as f64 / 800.0).round() as i64 * 800;
    let unit = |hundredths: i64| (hundredths + 50).div_euclid(100);
    let via = vec![(unit(p1.0 - ox), unit(moved - oy)), (unit(p3.0 - 1_600 - ox), unit(p3.1 - oy))];
    assert_eq!(intents.last(), Some(&Intent::Route(vec![("a -> y.a".to_owned(), via)])), "{intents:?}");
    let routed = |intents: &[Intent]| intents.iter().any(|intent| matches!(intent, Intent::Route(_)));
    // Alt and a drag draw a branch instead.
    let (alt, shift_alt) = (egui::Modifiers::ALT, egui::Modifiers::ALT | egui::Modifiers::SHIFT);
    let intents = drag_holding(&ctx, &mut canvas, (on, on + Vec2::new(0.0, 21.0)), 1.0, alt, &none);
    assert!(!routed(&intents), "{intents:?}");
    // The setting "drag on a wire" on `branch` swaps them: Alt moves the segment, a plain drag draws a branch.
    let branch = Shown { branch_on_drag: true, ..Shown::default() };
    canvas.cancel_wire();
    let intents = drag_holding(&ctx, &mut canvas, (on, on + Vec2::new(0.0, 21.0)), 2.0, alt, &branch);
    assert!(routed(&intents), "{intents:?}");
    canvas.cancel_wire();
    let intents = drag_with(&ctx, &mut canvas, (on, on + Vec2::new(0.0, 21.0)), 3.0, &branch);
    assert!(!routed(&intents), "{intents:?}");
    // With Shift+Alt in place of Alt, Shift+Alt is the modifier, and Alt alone is a plain drag.
    let shifted = Shown { branch_on_drag: true, route_with_shift_alt: true, ..Shown::default() };
    canvas.cancel_wire();
    let intents = drag_holding(&ctx, &mut canvas, (on, on + Vec2::new(0.0, 21.0)), 4.0, shift_alt, &shifted);
    assert!(routed(&intents), "{intents:?}");
    canvas.cancel_wire();
    let intents = drag_holding(&ctx, &mut canvas, (on, on + Vec2::new(0.0, 21.0)), 5.0, alt, &shifted);
    assert!(!routed(&intents), "{intents:?}");
}

/// Alt and a drag on a wire draw a branch of its value from a junction on the grid of 8 on the wire; dropped on an
/// input of its frame, it asks for the wire and its junction in one step (notation 2.4, 2.5). With the setting "drag on
/// a wire" on `branch`, a plain drag does.
#[test]
fn alt_and_a_drag_on_a_wire_draw_a_branch_from_a_junction() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(CHAIN, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let (path, (ox, oy)) = path_of(&drawn, "a");
    let ((sx, sy), (rx, _)) = (path[0], path[1]);
    let press = (sx + (rx - sx) / 2 + 300, sy + 200);
    // The junction: on the wire, at the line of the grid of 8 of the frame nearest the press.
    let jx = ox + ((press.0 - ox) as f64 / 800.0).round() as i64 * 800;
    let input = drawn.ports.iter().find(|port| port.name == "y.b").unwrap();
    let target = units_of((input.x, input.y));
    let intents = drag_holding(&ctx, &mut canvas, (units_of(press), target), 0.2, egui::Modifiers::ALT, &none);
    let unit = |hundredths: i64| (hundredths + 50).div_euclid(100);
    let wired = Intent::Wire {
        from: "a".to_owned(),
        to: "y.b".to_owned(),
        arm: None,
        replace: true,
        accept_mismatch: false,
        routes: vec![("a -> y.b".to_owned(), vec![(unit(jx - ox), unit(sy - oy))])],
        branch: true,
        through: Vec::new(),
        open: None,
    };
    assert_eq!(intents.last(), Some(&wired), "{intents:?}");
    canvas.cancel_wire();
    let branch = Shown { branch_on_drag: true, ..Shown::default() };
    let intents = drag_with(&ctx, &mut canvas, (units_of(press), target), 1.0, &branch);
    assert_eq!(intents.last(), Some(&wired), "{intents:?}");
}

/// The Alt that started a branch, held to the drop, does not count there: with "replace only with Alt", the input that
/// holds a constant refuses the branch; Alt let go and pressed again before the drop replaces it (notation 2.4).
#[test]
fn the_alt_that_starts_a_branch_is_not_read_at_its_drop() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(CHAIN, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let replacing = Shown { replace_with_alt: true, ..Shown::default() };
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &replacing);
    let (path, _) = path_of(&drawn, "a");
    let ((sx, sy), (rx, _)) = (path[0], path[1]);
    let from = units_of((sx + (rx - sx) / 2 + 300, sy + 200));
    // `y.b` holds the constant `1.0`. The drag starts at the first move, Alt down.
    let input = drawn.ports.iter().find(|port| port.name == "y.b").unwrap();
    let to = units_of((input.x, input.y));
    let wired = |intents: &[Intent]| intents.iter().any(|intent| matches!(intent, Intent::Wire { replace: true, .. }));
    let alt = egui::Modifiers::ALT;
    let intents = drag_holding(&ctx, &mut canvas, (from, to), 0.2, alt, &replacing);
    assert!(!wired(&intents), "{intents:?}");
    canvas.cancel_wire();
    let button = |at, pressed, modifiers| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers };
    let none = egui::Modifiers::NONE;
    let mut intents = Vec::new();
    for (at, events) in [
        vec![egui::Event::ModifiersChanged(alt), egui::Event::PointerMoved(from), button(from, true, alt)],
        vec![egui::Event::PointerMoved(from + (to - from) / 4.0)],
        vec![egui::Event::ModifiersChanged(none), egui::Event::PointerMoved(from + (to - from) / 2.0)],
        vec![egui::Event::ModifiersChanged(alt), egui::Event::PointerMoved(to)],
        vec![egui::Event::PointerMoved(to), button(to, false, alt)],
        vec![egui::Event::ModifiersChanged(none)],
    ]
    .into_iter()
    .enumerate()
    {
        intents.extend(frame_shown(&ctx, &mut canvas, 1.0 + at as f64 * 0.1, events, &replacing).2);
    }
    assert!(wired(&intents), "{intents:?}");
}

const FORK: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64, z: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n    z = core.add(a, 2.0)\n}\n";

/// A segment that two wires of a value share moves for both: the one dragged gets the route, and the other, which ran
/// along it, becomes its branch, its junction where it leaves it, moved with the segment (decision of the owner,
/// 2026-11-17). Escape before the drop asks for nothing.
#[test]
fn a_segment_shared_moves_for_every_wire_along_it() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = stacked(FORK);
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let wire = drawn.groups.iter().find_map(|group| group.wire.as_ref().filter(|wire| wire.value == "a")).unwrap();
    let (ox, oy) = drawn.bodies[wire.body].origin;
    let paths: Vec<&Vec<(i64, i64)>> = wire.readers.iter().map(|(_, path)| path).collect();
    // Both leave `a` across, then down the same vertical of the channel, each off it at the height of its reader.
    assert_eq!((paths[0].len(), paths[1].len()), (4, 4), "{paths:?}");
    assert_eq!((paths[0][1], paths[0][0]), (paths[1][1], paths[1][0]), "{paths:?}");
    let longer = if (paths[0][2].1 - paths[0][1].1).abs() >= (paths[1][2].1 - paths[1][1].1).abs() { 0 } else { 1 };
    let (dragged, other) = (paths[longer], paths[1 - longer]);
    let cx = dragged[1].0;
    let on = units_of((cx, (dragged[1].1 + other[2].1) / 2));
    // Escape before the drop: nothing.
    let escaped = {
        let button =
            |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        let mut intents = Vec::new();
        for (at, events) in [
            vec![egui::Event::PointerMoved(on), button(on, true)],
            vec![egui::Event::PointerMoved(on + Vec2::new(10.0, 0.0))],
            vec![key(egui::Key::Escape, egui::Modifiers::NONE)],
            vec![egui::Event::PointerMoved(on + Vec2::new(12.0, 0.0)), button(on + Vec2::new(12.0, 0.0), false)],
        ]
        .into_iter()
        .enumerate()
        {
            intents.extend(frame_shown(&ctx, &mut canvas, 0.1 + at as f64 * 0.1, events, &none).2);
        }
        intents
    };
    assert!(!escaped.iter().any(|intent| matches!(intent, Intent::Route(_))), "{escaped:?}");
    let intents = drag_with(&ctx, &mut canvas, (on, on + Vec2::new(10.0, 0.0)), 1.0, &none);
    let Some(Intent::Route(routes)) = intents.last() else { panic!("{intents:?}") };
    let names: Vec<&str> = routes.iter().map(|(name, _)| name.as_str()).collect();
    let (first, second) = if longer == 0 { ("a -> y.a", "a -> z.a") } else { ("a -> z.a", "a -> y.a") };
    assert_eq!(names, [first, second]);
    // Right by 10, to the nearest line of the grid of 8 of the frame; the other leaves the vertical moved, at its height.
    let moved = ox + ((cx + 1_000 - ox) as f64 / 800.0).round() as i64 * 800;
    let unit = |hundredths: i64| (hundredths + 50).div_euclid(100);
    assert_eq!(routes[1].1.first(), Some(&(unit(moved - ox), unit(other[2].1 - oy))), "{routes:?}");
    // With the setting "drag on a wire" on `branch`, a plain drag draws a branch instead.
    canvas.cancel_wire();
    let branch = Shown { branch_on_drag: true, ..Shown::default() };
    let intents = drag_with(&ctx, &mut canvas, (on, on + Vec2::new(10.0, 0.0)), 3.0, &branch);
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Route(_))), "{intents:?}");
}

/// A new drawing that draws the wire as it was does not end a segment being moved; one that draws it elsewhere does.
#[test]
fn a_segment_being_moved_goes_on_over_a_new_drawing() {
    let drawn = stacked(CHAIN);
    let (path, _) = path_of(&drawn, "a");
    let group = drawn.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "a")).unwrap();
    let on = units_of(((path[2].0 + path[3].0) / 2, path[2].1));
    let mut moving = rerouting::Rerouting::grab(&drawn, group, on, 1.0).unwrap();
    moving.by = 800;
    let again = moving.again(&drawn, &stacked(CHAIN)).unwrap();
    assert_eq!((again.segment, again.by), (moving.segment, 800));
    let other = stacked(&CHAIN.replace("core.add(a, 1.0)", "core.add(1.0, a)"));
    assert!(moving.again(&drawn, &other).is_none());
}

/// A segment dragged to the height of the terminal it leaves is level with it, and the wire is straight (notation 2.2,
/// 2.4, #327). `a`, `b` and `y`, each a D of one value in, stand on one line, `b` and `y` fixed 160 apart right of `a`;
/// the file routes the wire of `a` over them, 32 above their terminals. Dragged down by 30, the segment goes to the nearest line of the grid
/// of the frame, 32 down: the height of the terminals, on that grid too. Worked out from the rule: every point of the
/// route that the drop writes is on the line of the terminals.
#[test]
fn a_segment_dragged_to_the_height_of_its_terminal_makes_the_wire_straight() {
    let text = |layout: &str| {
        format!(
            "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {{\n    a = core.neg(x)\n    b = core.neg(a)\n    y = core.neg(b)\n}}\n{layout}"
        )
    };
    let plain = drawing(&text(""), &ViewState::default());
    let a = plain.placed.iter().position(|placed| placed.name == "a").unwrap();
    let (ax, ay) = plain.in_frame(a).unwrap();
    let (ax, ay) = (crate::rerouting::unit(ax), crate::rerouting::unit(ay));
    let out = plain.ports.iter().find(|port| port.placed == Some(a) && !port.input).unwrap();
    let height = crate::rerouting::unit(out.y - plain.bodies[out.body].origin.1);
    let routed = format!(
        "\nlayout {{\n    node b at ({}, {ay})\n    node y at ({}, {ay})\n    wire a -> b via ({}, {}) ({}, {height})\n}}\n",
        ax + 160,
        ax + 320,
        ax + 60,
        height - 32,
        ax + 100
    );
    let drawn = drawing(&text(&routed), &ViewState::default());
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let (path, (_, oy)) = path_of(&drawn, "a");
    // The segment over the nodes, 32 above the terminals.
    let top = path.windows(2).find(|pair| pair[0].1 == pair[1].1 && pair[0].1 < path[0].1).unwrap_or_else(|| panic!("{path:?}"));
    assert_eq!(((top[0].1 - oy) / 100, (path[0].1 - oy) / 100), (height - 32, height), "{path:?}");
    let on = units_of(((top[0].0 + top[1].0) / 2, top[0].1));
    let intents = drag_with(&ctx, &mut canvas, (on, on + Vec2::new(0.0, 30.0)), 0.2, &none);
    let Some(Intent::Route(routes)) = intents.last() else { panic!("{intents:?}") };
    assert_eq!(routes.len(), 1, "{routes:?}");
    assert_eq!(routes[0].0, "a -> b.x", "{routes:?}");
    assert!(routes[0].1.iter().all(|&(_, y)| y == height), "{routes:?}");
}

/// The fields in place of M1 step 4b (notation 2.6): what a double-click finds is the text that the drawing writes.
#[test]
fn a_field_in_place_opens_on_what_the_drawing_writes() {
    let text = "labcraft 1

use core
use string

fn main(x: f64) -> (y: f64, t: string) {
    sum = core.add(x, 1.5)
    t = string.format(\"{v}\", v: sum)
    y = sum
}
";
    let drawn = drawing(text, &ViewState::default());
    let placed = |name: &str| drawn.placed.iter().position(|found| found.name == name).unwrap();
    let pill = drawn.ports.iter().find(|port| port.placed == Some(placed("sum")) && port.literal == "1.5").and_then(|port| port.constant);
    assert!(pill.is_some(), "the pill of the constant");
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    assert!(canvas.edit_template("t"), "the template of a `string.format`");
    let field = canvas.field.as_ref().unwrap();
    // Between its quotes, which the host writes back.
    assert_eq!((&field.kind, field.text.as_str()), (&FieldKind::Template { node: "t".to_owned() }, "{v}"));
    canvas.field_refused(says!("no"));
    canvas.close_field();
    assert!(!canvas.field_open());
    assert!(!canvas.edit_template("sum"), "not a `string.format`");
}

/// A field opens on the constant as the file writes it, escapes kept, not on what the pill shows (notation 2.6).
#[test]
fn a_field_opens_on_the_text_of_the_file() {
    let text = "labcraft 1\n\nuse string\n\nfn main(x: f64) -> (t: string) {\n    t = string.format(\"say \\\"{v}\\\"\", v: x)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn, false);
    assert!(canvas.edit_template("t"));
    assert_eq!(canvas.field.as_ref().map(|field| field.text.as_str()), Some("say \\\"{v}\\\""));
}

/// Two pills that read the same: a double-click on one edits its own input (notation 2.6).
#[test]
fn a_pill_double_clicked_edits_its_own_input() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    sum = core.add(2.0, 2.0)\n    y = core.mul(x, sum)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let placed = drawn.placed.iter().position(|found| found.name == "sum").unwrap();
    for to in ["sum.a", "sum.b"] {
        let pill = drawn.ports.iter().find(|port| port.name == to).and_then(|port| port.constant).map(fields::units).expect("its pill");
        let (kind, shown, _, _, _) = fields::input_under(&drawn, placed, pill.center(), Vec2::ZERO, fields::INPUT_REACH, &|_| true).unwrap();
        assert_eq!((kind, shown.as_str()), (FieldKind::Constant { to: to.to_owned(), arm: None, held: true }, "2.0"));
    }
    // F2 on the node selected renames its value; Delete in focus takes the constant out; a field waiting for its answer
    // lets no other open.
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    canvas.found = select::Found::one(select::Hit::Node(placed));
    assert!(canvas.edit_name());
    assert_eq!(canvas.field.as_ref().map(|field| field.kind.clone()), Some(FieldKind::Rename { value: "sum".to_owned() }));
    canvas.close_field();
    canvas.port_focus = drawn.ports.iter().position(|found| found.name == "sum.b");
    assert_eq!(canvas.constant_in_focus(), Some(("sum.b".to_owned(), None)));
    assert_eq!(fields::unquoted("\"{v} V\""), "{v} V");
}

/// An output that takes the type of the value takes its last one, also where its type spells the unit otherwise (spec 3.3): `mV/V` is `mm/m`.
#[test]
fn a_value_out_of_a_loop_has_one_type_however_its_unit_is_spelled() {
    for (wanted, passage, refused) in [
        ("f64[mV/V]", "last", false),
        ("[f64[mV/V]]", "collect", false),
        ("f64[mm/m]", "last", false),
        ("[f64[mm/m]]", "collect", false),
        ("[f64[mV]]", "collect", true),
    ] {
        let text = format!(
            "labcraft 1\n\nuse core\n\nfn main(xs: [f64[mm/m]]) -> (out: {wanted}) {{\n    _ = for x in xs {{\n        e = core.neg(x)\n    }}\n    out = ?\n}}\n"
        );
        let shown = self::drawing(&text, &ViewState::default());
        let from = shown.ports.iter().position(|port| !port.input && port.name == "e").unwrap();
        let at = shown.ports.iter().position(|port| port.input && port.name == "output out").unwrap();
        let verdicts = labcraft_diagram::wiring(&shown, from);
        let Some(Some(labcraft_diagram::Verdict::Takes { exits, .. })) = verdicts.get(at) else { panic!("{wanted}: {:?}", verdicts.get(at)) };
        assert_eq!(wiring::passages(&shown, &shown.ports[from], &shown.ports[at], exits, false), vec![passage], "{wanted}");
        // The drop itself, whose array holds what the loop collects.
        let refusal = labcraft_diagram::passage_refusal(&shown, &shown.ports[from], &shown.ports[at], usize::from(passage == "collect"));
        assert_eq!(refusal.is_some(), refused, "{wanted}: {refusal:?}");
    }
}

/// Quick insertion offers a node for the type of the wire, however that and the signature of the node spell the unit (spec 3.3): `V*A` is `W`.
#[test]
fn quick_insertion_compares_types_however_their_units_are_spelled() {
    for (shape, text, fits) in [
        ("[f64[W]]", "[f64[V*A]]", true),
        ("[f64[V*A]]", "[f64[W]]", true),
        ("[f64[V*A]]", "[f64[V*A]]", true),
        ("[f64[W]]", "[f64[V]]", false),
        ("fn(T) -> (f64[V*A])", "fn(bool) -> (f64[W])", true),
        ("fn(T) -> (f64[W])", "fn(bool) -> (f64[V*A])", true),
        ("fn(T) -> (f64[W])", "fn(bool) -> (f64[V])", false),
    ] {
        let variables: &[&str] = if shape.contains("(T)") { &["T"] } else { &[] };
        let slot = |name: &str| serde_json::json!({ "name": name, "type": shape, "fit": { "shape": shape, "variables": variables } });
        let typed = serde_json::json!({ "inputs": [slot("a")], "outputs": [slot("b")] });
        let listed = insertion::Listed {
            name: "f".to_owned(),
            kind: "function".to_owned(),
            typed: serde_json::from_value(typed).unwrap(),
            ..Default::default()
        };
        let catalog = insertion::Catalog::new(&[listed]);
        for from_output in [true, false] {
            let wanted = insertion::Wanted { from_output, key: None, text: text.to_owned(), family: String::new() };
            assert_eq!(catalog.fits(catalog.entry("f").unwrap(), &wanted), fits.then_some(0), "{shape}, {text}, {from_output}");
        }
    }
}

/// Copy counts from the top-left corner of the nodes selected, as their `node … at` entries write it (spec 11), so that
/// Duplicate falls 16 to the right and 16 below; a paste without the pointer on the canvas falls in the view, on the grid
/// of 8 (notation 2.6; decision of the owner, 2026-11-17).
#[test]
fn copy_counts_from_the_corner_and_a_paste_falls_on_the_grid() {
    let fixed = format!("{WIRED}\nlayout {{\n    node a at (40, 80)\n    node b at (200, 120)\n}}\n");
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing(&fixed, &ViewState::default()), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let both = showing(&selecting(&["b", "a"], &[], &[]));
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &both);
    assert_eq!(canvas.selection_corner(&both.selection), Some((40, 80)));
    assert_eq!(canvas.selection_corner(&Selection::default()), None);
    let (_, at) = canvas.paste_at(&Shown::default(), None).unwrap();
    assert_eq!((at.0 % 8, at.1 % 8), (0, 0), "{at:?}");
    // A pointer off the canvas (on a menu) is no pointer.
    assert_eq!(canvas.paste_at(&Shown::default(), Some(Pos2::new(-5000.0, -5000.0))), Some((crate::InFrame::default(), at)));
}

/// An `error` out of a loop is a carry by default, so that a `loop` stops on it (spec 6.3), Alt a `last`; a `for
/// parallel` has no carry, so a `last` (decision of the owner, 2026-11-18).
#[test]
fn an_error_out_of_a_loop_is_a_carry_by_default() {
    for (head, default, other) in [("loop {", "carry", "last"), ("for x in xs {", "carry", "last"), ("for parallel x in xs {", "last", "collect")] {
        let text = format!(
            "labcraft 1\n\nuse time\n\nfn main(xs: [f64], err: error = none) -> (out: error) {{\n    _ = {head}\n        e = time.wait(1 s, err: err)\n{}    }}\n    out = err\n}}\n",
            if head.starts_with("loop") { "        until true\n" } else { "" }
        );
        let shown = self::drawing(&text, &ViewState::default());
        let from = shown.ports.iter().position(|port| !port.input && port.name == "e").unwrap();
        let verdicts = labcraft_diagram::wiring(&shown, from);
        let at = shown.ports.iter().position(|port| port.input && port.name == "output out").unwrap();
        let Some(Some(labcraft_diagram::Verdict::Takes { exits, .. })) = verdicts.get(at) else { panic!("{head}: {:?}", verdicts.get(at)) };
        assert_eq!(wiring::passages(&shown, &shown.ports[from], &shown.ports[at], exits, false), vec![default], "{head}");
        assert_eq!(wiring::passages(&shown, &shown.ports[from], &shown.ports[at], exits, true), vec![other], "{head}");
    }
    assert_eq!(wiring::passage_marks(&["carry"]), "↻ carry");
}

/// A `last` is a terminal of its own on the inner right edge (notation 5.1): the part it stands for is `last y`, as
/// `structure.remove_part` names it, and the wire to it ends at the output it gives (commands.md 9.2).
#[test]
fn a_last_is_a_part_of_its_loop() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: [f64], z: f64) {\n    all, top = for v in xs {\n        w = core.abs(v)\n        collect w\n        last w\n    }\n    y = all\n    z = top\n}\n";
    let drawing = drawing(text, &ViewState::default());
    let parts: Vec<(&str, &str)> =
        drawing.ports.iter().filter(|port| port.frame && !port.part.is_empty()).map(|port| (port.part.as_str(), port.name.as_str())).collect();
    assert!(parts.contains(&("collect all", "all")), "{parts:?}");
    assert!(parts.contains(&("last top", "top")), "{parts:?}");
}

/// A wire out of a loop takes the value out as the type of its input says (notation 2.5, decisions of the owner,
/// 2026-11-18): the value's type, a `last`; an array of it, a `collect`; neither, the default of the loop, a `collect`
/// for a `for` and a `last` for a `loop`; Alt takes the other one, in a `for parallel` too.
#[test]
fn a_wire_out_of_a_loop_chooses_its_passage_by_the_type_of_its_input() {
    let text = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: f64, z: [f64], k: bool) {\n    _ = for v in xs {\n        w = core.abs(v)\n    }\n    y = 0.0\n    z = xs\n    k = true\n}\n";
    let drawing = drawing(text, &ViewState::default());
    let from = drawing.ports.iter().position(|port| !port.input && port.name == "w").unwrap();
    let verdicts = labcraft_diagram::wiring(&drawing, from);
    let passage = |to: &str, alt: bool| {
        let at = drawing.ports.iter().position(|port| port.input && port.name == to).unwrap();
        let Some(Some(labcraft_diagram::Verdict::Takes { exits, .. })) = verdicts.get(at) else { panic!("{to}: {:?}", verdicts.get(at)) };
        wiring::passages(&drawing, &drawing.ports[from], &drawing.ports[at], exits, alt)
    };
    assert_eq!(passage("output y", false), vec!["last"]);
    assert_eq!(passage("output z", false), vec!["collect"]);
    assert_eq!(passage("output k", false), vec!["collect"]);
    // The type then judged is that of the passage: an `[f64]` is no `bool`, an `f64` is an `f64`.
    let port = |name: &str| drawing.ports.iter().find(|port| port.input && port.name == name).unwrap();
    assert!(labcraft_diagram::passage_refusal(&drawing, &drawing.ports[from], port("output k"), 1).is_some());
    assert!(labcraft_diagram::passage_refusal(&drawing, &drawing.ports[from], port("output y"), 0).is_none());
    assert!(labcraft_diagram::passage_refusal(&drawing, &drawing.ports[from], port("output z"), 1).is_none());
    // Alt takes the other one; the gesture makes no carry (decision of the owner, 2026-11-18).
    assert_eq!(passage("output y", true), vec!["collect"]);
    assert_eq!(passage("output z", true), vec!["last"]);
    assert_eq!(wiring::passage_marks(&["last", "collect"]), "⇥ last value  ·  ≡ collect");
    // The font of the panels has no `≡`: the signs are in that of the notation, the words in that of the panels.
    let ctx = context();
    install_fonts(&ctx);
    ctx.run_ui(egui::RawInput::default(), |_| {}).textures_delta.clear();
    let job = crate::signed(&ctx, &wiring::passage_marks(&["last", "collect", "carry"]), 13.0, egui::Color32::BLACK, 360.0);
    let runs: Vec<(&str, bool)> = job
        .sections
        .iter()
        .map(|section| {
            (job.text.get(section.byte_range.start.0..section.byte_range.end.0).unwrap(), section.format.font_id.family == crate::family())
        })
        .collect();
    let expected = [("⇥", true), (" last value  ·  ", false), ("≡", true), (" collect  ·  ", false), ("↻", true), (" carry", false)];
    assert_eq!(runs, expected);
    // The default of a `loop` is a `last`, and of a `for parallel` as of any `for`, a `collect`, Alt the other one.
    for (head, default, other) in [("loop {", "last", "collect"), ("for parallel v in xs {", "collect", "last")] {
        let text = format!(
            "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (k: bool) {{\n    _ = {head}\n        w = core.abs(1.0)\n{}    }}\n    k = true\n}}\n",
            if head.starts_with("loop") { "        until true\n" } else { "" }
        );
        let shown = self::drawing(&text, &ViewState::default());
        let from = shown.ports.iter().position(|port| !port.input && port.name == "w").unwrap();
        let verdicts = labcraft_diagram::wiring(&shown, from);
        let at = shown.ports.iter().position(|port| port.input && port.name == "output k").unwrap();
        let Some(Some(labcraft_diagram::Verdict::Takes { exits, .. })) = verdicts.get(at) else { panic!("{head}: {:?}", verdicts.get(at)) };
        assert_eq!(wiring::passages(&shown, &shown.ports[from], &shown.ports[at], exits, false), vec![default], "{head}");
        assert_eq!(wiring::passages(&shown, &shown.ports[from], &shown.ports[at], exits, true), vec![other], "{head}");
    }
}

/// The terminal of a part offers the other two kinds (notation 2.6, #215): no carry in a `for parallel`, and neither a
/// `collect` nor a `last` for a carry that the body reads, which the terminal inside knows by the wire that leaves it.
#[test]
fn a_part_offers_the_other_kinds_of_passage() {
    use crate::parts::passages_offered;
    let read = |to: &str| Some(format!("The body reads the carry `a`: a `{to}` has no value of the iteration before"));
    let passages_offered = |part: &str, parallel: bool, read_inside: bool| -> Vec<(&'static str, Option<String>)> {
        let offered = passages_offered(part, parallel, read_inside);
        offered.into_iter().map(|(to, why)| (to, why.map(|why| why.to_string()))).collect()
    };
    assert_eq!(passages_offered("carry a", false, false), vec![("collect", None), ("last", None)]);
    assert_eq!(passages_offered("carry a", false, true), vec![("collect", read("collect")), ("last", read("last"))]);
    assert_eq!(passages_offered("collect b", false, false), vec![("carry", None), ("last", None)]);
    let parallel = Some("A `for parallel` takes no carry (spec 6.2)".to_owned());
    assert_eq!(passages_offered("last b", true, false), vec![("carry", parallel), ("collect", None)]);
    assert!(passages_offered("in v", false, false).is_empty());
    let read = |text: &str| {
        let drawing = drawing(text, &ViewState::default());
        let port = drawing.ports.iter().find(|port| port.frame && !port.input && port.part == "carry a").unwrap();
        port.read
    };
    let reads = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: f64) {\n    a = for v in xs, carry a = 0.0 {\n        next a = core.add(a, v)\n    }\n    y = a\n}\n";
    let ignores = "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: f64) {\n    a = for v in xs, carry a = 0.0 {\n        next a = core.abs(v)\n    }\n    y = a\n}\n";
    assert!(read(reads));
    assert!(!read(ignores));
}

/// A carry of an `error` stops a `loop` on the first error (spec 6.3): the entry that removes or adds that stop says so
/// (decision of the owner, 2026-11-18), and the terminal of such a carry has the type `error`.
#[test]
fn a_part_that_changes_the_stop_on_error_says_so() {
    use crate::parts::passage_warning;
    assert!(passage_warning("carry", "last", true).is_some_and(|text| text.contains("no longer stops")));
    assert!(passage_warning("last", "carry", true).is_some_and(|text| text.contains("will stop")));
    assert_eq!(passage_warning("collect", "last", true), None);
    assert_eq!(passage_warning("carry", "collect", false), None);
    let text = "labcraft 1\n\nfn main(e: error) -> (y: error) {\n    err = loop carry err = none {\n        next err = e\n        until true\n    }\n    y = err\n}\n";
    let drawing = drawing(text, &ViewState::default());
    let port = drawing.ports.iter().find(|port| port.frame && !port.input && port.part == "carry err").unwrap();
    assert_eq!(port.ty.and_then(|ty| drawing.types.get(ty)).map(String::as_str), Some("error"));
}

/// Points of a structure, in units: on its header (just under its top edge, in its middle), on its left edge (just above
/// its bottom edge, where no terminal is), on its right edge (in its middle) and on its bottom-right corner.
fn edges_of(drawing: &Drawing, name: &str) -> [Pos2; 4] {
    let placed = drawing.placed.iter().find(|placed| placed.name == name).unwrap();
    let (x, y, width, height) = (placed.x as f32 / 100.0, placed.y as f32 / 100.0, placed.width as f32 / 100.0, placed.height as f32 / 100.0);
    [
        Pos2::new(x + width / 2.0, y + 3.0),
        Pos2::new(x + 2.0, y + height - 10.0),
        Pos2::new(x + width - 2.0, y + height / 2.0),
        Pos2::new(x + width - 2.0, y + height - 2.0),
    ]
}

/// A named `for` with a terminal on each edge, and an unnamed `loop` with none (issue #214); the `for` again, its frame
/// grown to the left to hold its node (#887).
const STRUCTURES: [&str; 3] = [
    "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: [f64]) {\n    ys = for v in xs {\n        w = core.abs(v)\n        collect w\n    }\n    y = ys\n}\n",
    "labcraft 1\n\nfn main() -> (y: f64) {\n    _ = loop {\n        until true\n    }\n    y = 0.0\n}\n",
    "labcraft 1\n\nuse core\n\nfn main(xs: [f64]) -> (y: [f64]) {\n    ys = for v in xs {\n        w = core.abs(v)\n        collect w\n    }\n    y = ys\n}\n\n\
     layout {\n    node w at (-72, 48)\n}\n",
];

#[test]
fn a_structure_moves_when_dragged_by_its_header_or_its_left_edge() {
    for text in STRUCTURES {
        let ctx = context();
        install_fonts(&ctx);
        let mut canvas = Canvas::new();
        let drawn = drawing(text, &ViewState::default());
        let name = drawn.placed.iter().find(|placed| !placed.holds.is_empty()).map(|placed| placed.name.clone()).unwrap();
        canvas.set_drawing(drawn.clone(), false);
        canvas.set_viewport(1.0, Vec2::ZERO);
        let none = Shown::default();
        frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
        let [header, left, ..] = edges_of(&drawn, &name);
        for (rank, from) in [header, left].into_iter().enumerate() {
            let intents = drag_with(&ctx, &mut canvas, (from, from + Vec2::new(40.0, 24.0)), 1.0 + rank as f64, &none);
            assert!(intents.contains(&moving_of(&[name.as_str()], (40, 24))), "{name} from {from:?}: {intents:?}");
            canvas.cancel_move();
        }
    }
}

#[test]
fn the_right_edge_the_bottom_edge_or_the_corner_resizes_a_structure_on_the_grid() {
    for text in STRUCTURES {
        let ctx = context();
        install_fonts(&ctx);
        let mut canvas = Canvas::new();
        let drawn = drawing(text, &ViewState::default());
        let placed = drawn.placed.iter().find(|placed| !placed.holds.is_empty()).unwrap();
        let name = placed.name.clone();
        // Its size from the corner that its entry places, in units, as the drawing gives it; an edge moves by whole steps
        // of the grid of 8, as a node does (30 is 32, 41 is 40).
        let (width, height) = ((placed.width - placed.back) / 100, (placed.height - placed.over) / 100);
        let on_grid = |from: i64, by: i64| from + (by as f32 / 8.0).round() as i64 * 8;
        canvas.set_drawing(drawn.clone(), false);
        canvas.set_viewport(1.0, Vec2::ZERO);
        let none = Shown::default();
        frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
        let [_, _, right, corner] = edges_of(&drawn, &name);
        let resize = |size| Intent::Resize { structure: Some(name.clone()), size: Some(size) };
        let intents = drag_with(&ctx, &mut canvas, (right, right + Vec2::new(30.0, 50.0)), 1.0, &none);
        assert_eq!(intents, vec![resize((on_grid(width, 30), height))], "{name}");
        canvas.cancel_move();
        let intents = drag_with(&ctx, &mut canvas, (corner, corner + Vec2::new(30.0, 41.0)), 2.0, &none);
        assert_eq!(intents, vec![resize((on_grid(width, 30), on_grid(height, 41)))], "{name}");
        canvas.cancel_move();
        // Never under what it holds: pulled far in, it stops at its least size.
        let least = (placed.least.0 + 99) / 100;
        let intents = drag_with(&ctx, &mut canvas, (right, right - Vec2::new(500.0, 0.0)), 3.0, &none);
        let expected = if least == width { Vec::new() } else { vec![resize((least, height))] };
        assert_eq!(intents, expected, "{name}");
    }
}

#[test]
fn the_corner_of_the_frame_of_the_function_resizes_it() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(STRUCTURES[0], &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let body = drawn.bodies.first().unwrap();
    let (x, y, width, height) = body.frame;
    let corner = Pos2::new((x + width) as f32 / 100.0 + 2.0, (y + height) as f32 / 100.0 + 2.0);
    let size = ((x + width - body.origin.0) / 100, (y + height - body.origin.1) / 100);
    let on_grid = |from: i64, by: i64| from + (by as f32 / 8.0).round() as i64 * 8;
    let intents = drag_with(&ctx, &mut canvas, (corner, corner + Vec2::new(64.0, 40.0)), 1.0, &none);
    assert_eq!(intents, vec![Intent::Resize { structure: None, size: Some((on_grid(size.0, 64), on_grid(size.1, 40))) }]);
}

#[test]
fn a_terminal_on_the_edge_of_a_structure_draws_a_wire_and_never_resizes() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(STRUCTURES[0], &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    // The output `ys` of the `for` straddles its right edge, in the band that resizes it: the terminal is what a press
    // takes (notation 2.6).
    let from = port_of(&drawn, "ys", false);
    let intents = drag_with(&ctx, &mut canvas, (from, from + Vec2::new(0.0, 120.0)), 1.0, &none);
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Resize { .. })), "{intents:?}");
}

#[test]
fn a_frame_of_fixed_size_shows_its_corner_under_the_setting() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    // The `for` of [`STRUCTURES`] and the function, each with a size larger than their content.
    let text = format!("{}\nlayout {{\n    frame size (640, 400)\n    frame ys size (320, 200)\n}}\n", STRUCTURES[0]);
    let drawn = drawing(&text, &ViewState::default());
    let ys = drawn.placed.iter().position(|placed| placed.name == "ys").unwrap();
    assert_eq!(drawn.placed.get(ys).and_then(|placed| placed.size), Some((32_000, 20_000)));
    assert_eq!(drawn.bodies.first().and_then(|body| body.size), Some((64_000, 40_000)));
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    // Three diagonals for each corner, as segments: those of the two frames with the setting only.
    let segments = |shapes: &[ClippedShape]| shapes.iter().filter(|shape| matches!(shape.shape, egui::Shape::LineSegment { .. })).count();
    let marked = Shown { mark_fixed: true, ..Shown::default() };
    let (with, _, _) = frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &marked);
    let (without, _, _) = frame_shown(&ctx, &mut canvas, 0.1, Vec::new(), &Shown::default());
    assert_eq!(segments(&with), segments(&without) + 6);
    assert_eq!(crate::sizing::tooltip(&drawn, Some(ys)), "Size fixed (`frame ys size (320, 200)` in `layout`). Right-click › Remove the fixed size");
    assert_eq!(crate::sizing::tooltip(&drawn, None), "Size fixed (`frame size (640, 400)` in `layout`). Right-click › Remove the fixed size");
}

// The signature on the canvas (notation 2.4; decisions of the owner, 2026-11-19). The intents expected are written by
// hand from the rule: a terminal of a node that holds nothing becomes a terminal of the function of its name and type.

const SCALED: &str = "labcraft 1\n\nfn main(low: f64[V] = 220 V) -> (y: f64[V]) {\n    y = low\n    r = scale(?)\n}\n";
const SCALE: &str = "labcraft 1\n\nfn scale(v: f64[V], k: f64 = 2) -> (r: f64) {\n    r = 1.0\n}\n";

fn scaled() -> Arc<Drawing> {
    drawing_of(&[("main.lcf", SCALED), ("scale.lcf", SCALE)], &ViewState::default())
}

fn port_named(drawing: &Drawing, name: &str, input: bool) -> usize {
    drawing.ports.iter().position(|port| port.name == name && port.input == input && !port.frame).unwrap_or_else(|| panic!("no port {name}"))
}

#[test]
fn a_terminal_of_a_node_that_holds_nothing_becomes_one_of_the_function() {
    let drawing = scaled();
    let hole = port_named(&drawing, "r.v", true);
    assert_eq!(
        signature::make(&drawing, hole),
        Some(Intent::MakeTerminal {
            terminal: "input v".to_owned(),
            ty: "f64[V]".to_owned(),
            from: "v".to_owned(),
            to: "r.v".to_owned(),
            arm: None,
            default: None,
            replace: false,
            y: None,
        })
    );
    // The output `r`, read by nothing, keeps its own name.
    let output = port_named(&drawing, "r", false);
    assert_eq!(
        signature::make(&drawing, output),
        Some(Intent::MakeTerminal {
            terminal: "output r".to_owned(),
            ty: "f64".to_owned(),
            from: "r".to_owned(),
            to: "output r".to_owned(),
            arm: None,
            default: None,
            replace: true,
            y: None,
        })
    );
    // `k` holds its default: it holds nothing, and its name is free.
    assert!(signature::make(&drawing, port_named(&drawing, "r.k", true)).is_some());
}

#[test]
fn a_name_that_the_drawing_shows_is_numbered() {
    let text = "labcraft 1\n\nfn main(v: f64[V]) -> (y: f64[V]) {\n    y = v\n    r = scale(?)\n}\n";
    let drawing = drawing_of(&[("main.lcf", text), ("scale.lcf", SCALE)], &ViewState::default());
    let hole = port_named(&drawing, "r.v", true);
    assert!(matches!(signature::make(&drawing, hole), Some(Intent::MakeTerminal { terminal, from, .. }) if terminal == "input v2" && from == "v2"));
}

/// A file of a library that a test imports for its name alone.
const IMPORTED: &str = "labcraft 1\n\nfn g() -> () {}\n";

/// R-1: no value takes the name that a `use` of its file binds, the first segment, `a` for `use a.b`; `b` stays free. The
/// inputs `a` and `b` of `pick` hold their defaults, so each can be made an input of the function.
#[test]
fn a_name_that_an_import_binds_is_numbered() {
    let pick = "labcraft 1\n\nfn pick(a: f64 = 1.0, b: f64 = 1.0) -> (r: f64) {\n    r = 1.0\n}\n";
    let given = |path: &str, import: &str, to: &str| {
        let main = format!("labcraft 1\n\nuse {import}\n\nfn main() -> (y: f64) {{\n    y = pick()\n}}\n");
        let drawing = drawing_of(&[("main.lcf", main.as_str()), ("pick.lcf", pick), (path, IMPORTED)], &ViewState::default());
        match signature::make(&drawing, port_named(&drawing, to, true)) {
            Some(Intent::MakeTerminal { terminal, from, .. }) => (terminal, from),
            other => panic!("no input made of {to}: {other:?}"),
        }
    };
    assert_eq!(given("a/g.lcf", "a", "y.a"), ("input a2".to_owned(), "a2".to_owned()));
    assert_eq!(given("a/b/g.lcf", "a.b", "y.a"), ("input a2".to_owned(), "a2".to_owned()));
    assert_eq!(given("a/b/g.lcf", "a.b", "y.b"), ("input b".to_owned(), "b".to_owned()));
}

/// The input that "Make an input of the function" makes of the terminal `x` of a call, in a library of these other files.
fn input_made_of_x(types: &[(&str, &str)]) -> String {
    let main = "labcraft 1\n\nuse dev\n\nfn main() -> (y: f64) {\n    y = dev.get()\n}\n";
    let get = "labcraft 1\n\nfn get(x: f64 = 1.0) -> (r: f64) {\n    r = x\n}\n";
    let drawing = drawing_of(&[&[("main.lcf", main), ("dev/get.lcf", get)][..], types].concat(), &ViewState::default());
    match signature::make(&drawing, port_named(&drawing, "y.x", true)) {
        Some(Intent::MakeTerminal { terminal, .. }) => terminal,
        other => panic!("no input made: {other:?}"),
    }
}

/// R-1: no value takes the name of a type of the library whose variants a path can name; that name is numbered (N-14).
#[test]
fn an_input_made_leaves_the_name_of_a_type_of_the_library() {
    assert_eq!(input_made_of_x(&[("x.lct", "labcraft 1\n\ntype x = enum { Fast, Slow }\n")]), "input x2");
}

/// R-1, spec 3.2: a value can take the name of an opaque type and of an alias of one, and that of a type of another library.
#[test]
fn an_input_made_takes_the_name_of_an_opaque_type_or_of_a_type_of_another_library() {
    let conn = ("conn.lct", "labcraft 1\n\ntype conn = opaque\n");
    assert_eq!(input_made_of_x(&[("x.lct", "labcraft 1\n\ntype x = opaque\n")]), "input x");
    assert_eq!(input_made_of_x(&[conn, ("x.lct", "labcraft 1\n\ntype x = conn\n")]), "input x");
    assert_eq!(input_made_of_x(&[("other/x.lct", "labcraft 1\n\ntype x = enum { Fast, Slow }\n")]), "input x");
}

#[test]
fn a_wired_terminal_is_not_made_one_of_the_function() {
    let drawing = scaled();
    // `y` takes the wire of `low`.
    let text = "labcraft 1\n\nfn main(low: f64[V]) -> (y: f64) {\n    y = scale(low)\n}\n";
    let wired = drawing_of(&[("main.lcf", text), ("scale.lcf", SCALE)], &ViewState::default());
    assert_eq!(signature::makeable(&wired, port_named(&wired, "y.v", true)), None);
    // A terminal of the frame is one already.
    let frame = drawing.ports.iter().position(|port| port.frame && port.placed.is_none()).unwrap();
    assert_eq!(signature::makeable(&drawing, frame), None);
}

// An input of a structure that takes a constant (notation 2.6, #831). The intents expected are written by hand from the
// issue: the name of what the input gives, numbered when the drawing shows it (N-14), `stop` for an `until`, a reserved
// word; the type that `check` gives it; the constant it held as the default.

const PARTS: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, on: bool) -> (a: f64, b: f64, c: f64) {\n    a = match on {\n        true => yield 1.5\n        false => yield ?\n    }\n    b = loop carry s = 0.5 {\n        next s = 2.5\n        until ?\n    }\n    c = core.mul(x, 3.0)\n}\n";

fn input_of_a_structure(drawing: &Drawing, name: &str, arm: &str) -> usize {
    drawing.ports.iter().position(|port| port.input && port.name == name && port.arm == arm).unwrap_or_else(|| panic!("no input {name} {arm}"))
}

fn made(terminal: &str, ty: &str, to: &str, arm: Option<&str>, default: Option<&str>) -> Option<Intent> {
    let from = terminal.strip_prefix("input ").unwrap_or(terminal).to_owned();
    Some(Intent::MakeTerminal {
        terminal: terminal.to_owned(),
        ty: ty.to_owned(),
        from,
        to: to.to_owned(),
        arm: arm.map(str::to_owned),
        default: default.map(str::to_owned),
        replace: default.is_some(),
        y: None,
    })
}

#[test]
fn an_input_of_a_structure_becomes_one_of_the_function() {
    let drawing = drawing_of(&[("main.lcf", PARTS)], &ViewState::default());
    let make = |name: &str, arm: &str| signature::make(&drawing, input_of_a_structure(&drawing, name, arm));
    // The initial value of the carry `s`, which the body shows: `s2`, its constant the default.
    assert_eq!(make("b.s", ""), made("input s2", "f64", "b.s", None, Some("0.5")));
    // A `next` gives its carry, a `yield` the output `a`, of its arm.
    assert_eq!(make("b.next.s", ""), made("input s2", "f64", "b.next.s", None, Some("2.5")));
    assert_eq!(make("a", "true"), made("input a2", "f64", "a", Some("true"), Some("1.5")));
    // A hole: no default.
    assert_eq!(make("b.until", ""), made("input stop", "bool", "b.until", None, None));
}

#[test]
fn a_hole_on_the_initial_value_of_a_carry_becomes_an_input_of_the_function() {
    let text =
        "labcraft 1\n\nfn main(x: f64) -> (b: f64) {\n    b = loop carry total: f64 = ? {\n        next total = x\n        until true\n    }\n}\n";
    let drawing = drawing_of(&[("main.lcf", text)], &ViewState::default());
    let at = input_of_a_structure(&drawing, "b.total", "");
    assert_eq!(signature::make(&drawing, at), made("input total2", "f64", "b.total", None, None));
}

#[test]
fn an_input_of_a_structure_whose_type_is_not_known_is_greyed() {
    let text = "labcraft 1\n\nfn main() -> (b: f64) {\n    b = 1.0\n    t = loop carry s = ? {\n        next s = ?\n        until true\n    }\n}\n";
    let drawing = drawing_of(&[("main.lcf", text)], &ViewState::default());
    let at = input_of_a_structure(&drawing, "t.s", "");
    assert_eq!(signature::in_the_menu(&drawing, at), Some((true, None)));
    assert_eq!(signature::make(&drawing, at), None);
}

/// A constant too long for a field (`LITERAL_BYTES`, 4096), whose text the drawing does not give, would be a default cut:
/// the entry is greyed (decision of the owner, 2026-12-22).
#[test]
fn an_input_of_a_structure_that_holds_a_constant_too_long_is_greyed() {
    let long = "x".repeat(5000);
    let text = format!(
        "labcraft 1\n\nfn main(on: bool) -> (a: string) {{\n    a = match on {{\n        true => yield \"{long}\"\n        false => yield \"\"\n    }}\n}}\n"
    );
    let drawing = drawing_of(&[("main.lcf", &text)], &ViewState::default());
    let at = input_of_a_structure(&drawing, "a", "true");
    assert_eq!(signature::in_the_menu(&drawing, at), Some((true, Some("string".to_owned()))));
    assert!(signature::cut_constant(&drawing, at));
    assert_eq!(signature::make(&drawing, at), None);
}

#[test]
fn a_wired_input_of_a_structure_is_not_offered() {
    let text = "labcraft 1\n\nfn main(xs: [f64], x: f64) -> (b: f64) {\n    b = for v in xs, carry s = x {\n        next s = v\n    }\n}\n";
    let drawing = drawing_of(&[("main.lcf", text)], &ViewState::default());
    assert_eq!(signature::in_the_menu(&drawing, input_of_a_structure(&drawing, "b.s", "")), None);
    assert_eq!(signature::in_the_menu(&drawing, input_of_a_structure(&drawing, "b.next.s", "")), None);
}

#[test]
fn the_name_and_the_default_of_a_terminal_of_the_frame_open_their_fields() {
    let drawing = scaled();
    let text_at = |wanted: &str| {
        drawing
            .groups
            .iter()
            .filter(|group| group.terminals.is_some() && group.placed.is_none())
            .flat_map(|group| &group.shapes)
            .find_map(|shape| match shape {
                labcraft_diagram::Shape::Text { x, y, size, runs, .. } if runs.iter().map(|run| run.text.as_str()).collect::<String>() == wanted => {
                    Some(Pos2::new(*x as f32 / 100.0 + 2.0, *y as f32 / 100.0 - *size as f32 / 300.0))
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("no text {wanted}"))
    };
    let name = signature::text_under(&drawing, text_at("low")).map(|(kind, text, ..)| (kind, text));
    assert_eq!(name, Some((FieldKind::TerminalName { terminal: "input low".to_owned() }, "low".to_owned())));
    let default = signature::text_under(&drawing, text_at("220 V")).map(|(kind, text, ..)| (kind, text));
    assert_eq!(default, Some((FieldKind::TerminalDefault { terminal: "input low".to_owned() }, "220 V".to_owned())));
    assert_eq!(signature::frame_default(&drawing, "input low"), "220 V");
}

/// The title of the frame, `fn` and the name (notation 2): a double-click on it, or F2 with nothing selected, renames
/// the function (decision of the owner, 2026-11-19).
#[test]
fn the_title_of_the_frame_opens_the_name_of_the_function() {
    let drawing = drawing(WIRED, &ViewState::default());
    let (name, at) = signature::title(&drawing).unwrap();
    assert_eq!(name, "main");
    assert_eq!(signature::title_under(&drawing, at + Vec2::new(4.0, 2.0)).map(|(name, _)| name), Some("main".to_owned()));
    assert_eq!(signature::title_under(&drawing, at + Vec2::new(0.0, 200.0)), None);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing, false);
    assert!(canvas.edit_name());
    assert_eq!(canvas.field.as_ref().map(|field| (field.kind.clone(), field.text.clone())), Some((FieldKind::FunctionName, "main".to_owned())));
}

#[test]
fn the_edges_of_the_frame_of_the_function_are_its_sides() {
    let drawing = scaled();
    let (x, y, width, height) = drawing.bodies[0].frame;
    let (left, right, middle) = (x as f32 / 100.0, (x + width) as f32 / 100.0, (y + height / 2) as f32 / 100.0);
    assert_eq!(signature::function_edge(&drawing, Pos2::new(left + 1.0, middle), 4.0), Some(true));
    assert_eq!(signature::function_edge(&drawing, Pos2::new(right - 1.0, middle), 4.0), Some(false));
    assert_eq!(signature::function_edge(&drawing, Pos2::new((left + right) / 2.0, middle), 4.0), None);
}

/// Ctrl and Up on a terminal of the frame of the function selected alone: to the next place on the grid of 8 that way,
/// the presses that follow one another one `terminal.move` (notation 2.4, 2.6). `x` is the first input: nothing above it.
#[test]
fn a_run_of_ctrl_and_up_moves_a_terminal_of_the_frame_along_its_edge() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let x = showing(&selecting(&[], &[], &["input x"]));
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &x);
    // The focus comes with a click on it, which selects it.
    let clicked = click_with(&ctx, &mut canvas, port_of(&drawn, "x", false), 0.1, egui::Modifiers::NONE, &x);
    assert!(clicked.1.contains(&selecting(&[], &[], &["input x"])), "{clicked:?}");
    let ctrl = egui::Modifiers::COMMAND;
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.5, vec![key(egui::Key::ArrowUp, ctrl)], &x);
    assert_eq!(intents, Vec::new(), "a run asks for nothing while it goes on");
    // Left and Right do not take a terminal off its edge.
    frame_shown(&ctx, &mut canvas, 0.6, vec![key(egui::Key::ArrowLeft, ctrl)], &x);
    frame_shown(&ctx, &mut canvas, 0.7, vec![key(egui::Key::ArrowUp, ctrl)], &x);
    let port = port_of(&drawn, "x", false);
    let origin = drawn.bodies[0].origin.1 as f32 / 100.0;
    let start = (port.y - origin).round() as i64;
    let once = ((start - 8) as f32 / 8.0).round() as i64 * 8;
    assert_eq!(canvas.end_run(), Some(Intent::MoveTerminal { terminal: "input x".to_owned(), y: once - 8 }));
    assert_eq!(canvas.end_run(), None);
}

/// `x` fixed by the file.
const TERMINAL_FIXED: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64, flag: bool) -> (y: f64) {\n    a = core.add(x, 1.0)\n    b = core.mul(a, 2.0)\n    y = b\n}\n\nlayout {\n    input x at 200\n}\n";

#[test]
fn a_fixed_terminal_of_the_frame_shows_its_pin_under_the_setting() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(TERMINAL_FIXED, &ViewState::default());
    let fixed: Vec<&str> = drawn.ports.iter().filter(|port| port.fixed).map(|port| port.caption.as_str()).collect();
    assert_eq!(fixed, ["x"]);
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let lines = |shapes: &[ClippedShape]| shapes.iter().filter(|shape| matches!(shape.shape, egui::Shape::Path(_))).count();
    let (with, _, _) = frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &Shown { mark_fixed: true, ..Shown::default() });
    let (without, _, _) = frame_shown(&ctx, &mut canvas, 0.1, Vec::new(), &Shown::default());
    assert!(lines(&with) > lines(&without), "{} {}", lines(&with), lines(&without));
}

/// A new drawing during a drag of a terminal of the frame does not end it: the drop asks for its move, as for a node.
#[test]
fn a_terminal_dragged_goes_on_over_a_new_drawing() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(WIRED, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let shown = Shown::default();
    let x = port_of(&drawn, "x", false);
    let to = x - Vec2::new(0.0, 48.0);
    // Alt and a drag on its dot move it (notation 2.6).
    let alt = egui::Modifiers::ALT;
    let button = |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: alt };
    let held = egui::Event::ModifiersChanged(alt);
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &shown);
    frame_shown(&ctx, &mut canvas, 0.1, vec![held.clone(), egui::Event::PointerMoved(x), button(x, true)], &shown);
    frame_shown(&ctx, &mut canvas, 0.2, vec![held.clone(), egui::Event::PointerMoved(x - Vec2::new(0.0, 20.0))], &shown);
    canvas.set_drawing(drawn.clone(), false);
    frame_shown(&ctx, &mut canvas, 0.3, vec![held.clone(), egui::Event::PointerMoved(to)], &shown);
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.4, vec![held, egui::Event::PointerMoved(to), button(to, false)], &shown);
    let origin = drawn.bodies[0].origin.1 as f32 / 100.0;
    let expected = ((x.y - origin - 48.0) / 8.0).round() as i64 * 8;
    assert_eq!(intents, vec![Intent::MoveTerminal { terminal: "input x".to_owned(), y: expected }]);
}

// Alt and a drag on a terminal of a block (notation 2.4, spec 11.2): the places are 8 apart, a block of 40 has 4 on each
// side (40 / 8 - 1), the first place of the top side is `after:`'s.

const BLOCK_CALLEE: &str = "labcraft 1\n\nfn g(x: f64, y: f64, z: f64) -> (n: i64) {\n    n = 1\n}\n";
const BLOCK_MAIN: &str = "labcraft 1\n\nfn main(a: f64) -> (r: i64) {\n    r = g(a, a, a)\n}\n";

/// The drawing, the block of the call to `g` and a drag of its input `x`.
fn block_drag() -> (Arc<Drawing>, usize, blockdrag::BlockDrag, Pos2) {
    let drawing = drawing_of(&[("main.lcf", BLOCK_MAIN), ("g.lcf", BLOCK_CALLEE)], &ViewState::default());
    let placed = drawing.placed.iter().position(|node| !node.callee.is_empty()).expect("the call is a block of the project");
    let port = drawing.ports.iter().position(|port| port.placed == Some(placed) && port.caption == "x" && port.input).expect("x");
    let origin = Pos2::new(drawing.placed[placed].x as f32 / 100.0, drawing.placed[placed].y as f32 / 100.0);
    let drag = blockdrag::BlockDrag::new(&drawing, port, origin).expect("a block of the project");
    (drawing, placed, drag, origin)
}

#[test]
fn a_terminal_goes_to_the_nearest_side_and_place_of_the_pointer() {
    let (drawing, _, mut drag, origin) = block_drag();
    // `x` starts on the left, place 1 (the first free place from the top).
    assert_eq!(drag.from, (blockdrag::Side::Left, 1));
    assert!(!drag.changed());
    let mut to = |dx: f32, dy: f32| {
        drag.set_at(&drawing, origin + Vec2::new(dx, dy));
        drag.to
    };
    // The block is 40 by 40. 1 from the left edge, 17 down: 17 / 8 = 2.1, place 2.
    assert_eq!(to(1.0, 17.0), (blockdrag::Side::Left, 2));
    // 1 from the right edge (x = 39), 30 down: 30 / 8 = 3.75, place 4.
    assert_eq!(to(39.0, 30.0), (blockdrag::Side::Right, 4));
    // 1 below the top edge, 25 along: 25 / 8 = 3.1, place 3.
    assert_eq!(to(25.0, 1.0), (blockdrag::Side::Top, 3));
    // Never the first place of the top side, which is `after:`'s: 2 along is place 0, which the top side takes as place 2.
    assert_eq!(to(2.0, 0.0), (blockdrag::Side::Top, 2));
    assert_eq!(to(9.0, 0.0), (blockdrag::Side::Top, 2));
    // Past the last place of a side: the last. 4 places: 32.
    assert_eq!(to(1.0, 100.0), (blockdrag::Side::Left, 4));
    assert_eq!(to(39.0, 100.0), (blockdrag::Side::Right, 4));
    assert_eq!(to(100.0, 1.0), (blockdrag::Side::Top, 4));
    // 1 above the bottom edge (y = 39), 25 along: place 3. The bottom side has the places of the top, its first one too
    // (spec 11.2, #254): 9 along is place 1. Past the last: 4.
    assert_eq!(to(25.0, 39.0), (blockdrag::Side::Bottom, 3));
    assert_eq!(to(9.0, 39.0), (blockdrag::Side::Bottom, 1));
    assert_eq!(to(100.0, 39.0), (blockdrag::Side::Bottom, 4));
    assert!(drag.changed());
}

#[test]
fn a_side_without_a_free_place_is_never_offered() {
    // `top 1`: the only place of the top side is `after:`'s (spec 11.2), so a pointer on the top edge goes to the nearest
    // side that has one. The block is 16 wide and, its left side keeping the 4 places of a small block, 40 high.
    let callee = format!("{BLOCK_CALLEE}\nterminals {{\n    top 1\n}}\n");
    let drawing = drawing_of(&[("main.lcf", BLOCK_MAIN), ("g.lcf", &callee)], &ViewState::default());
    let placed = drawing.placed.iter().position(|node| !node.callee.is_empty()).expect("the call");
    let port = drawing.ports.iter().position(|port| port.placed == Some(placed) && port.caption == "x" && port.input).expect("x");
    let origin = Pos2::new(drawing.placed[placed].x as f32 / 100.0, drawing.placed[placed].y as f32 / 100.0);
    let mut drag = blockdrag::BlockDrag::new(&drawing, port, origin).expect("a block of the project");
    // On the top edge, 12 along: nearer the right edge (4 away) than the left (12): right, place 0 taken as 1.
    drag.set_at(&drawing, origin + Vec2::new(12.0, 0.0));
    assert_eq!(drag.to, (blockdrag::Side::Right, 1));
    drag.set_at(&drawing, origin + Vec2::new(3.0, 0.0));
    assert_eq!(drag.to, (blockdrag::Side::Left, 1));
}

#[test]
fn the_free_places_are_all_but_its_own_and_the_first_of_the_top() {
    let (drawing, _, drag, _) = block_drag();
    // A place held by default is free (commands.md 9.4): only the place of `x` itself, left 1, is left out, and top 1, which
    // is `after:`'s. The top side lists places 2 to 4, then each place of the left and the right in turn, then the bottom
    // side its places 1 to 4 (spec 11.2, #254).
    use blockdrag::Side::{Bottom, Left, Right, Top};
    assert_eq!(
        drag.free(&drawing),
        [
            (Top, 2),
            (Top, 3),
            (Top, 4),
            (Right, 1),
            (Left, 2),
            (Right, 2),
            (Left, 3),
            (Right, 3),
            (Left, 4),
            (Right, 4),
            (Bottom, 1),
            (Bottom, 2),
            (Bottom, 3),
            (Bottom, 4)
        ]
    );
}

// The block of the view `Block` (ide.md 3): a drag on a terminal moves it to a place, a drag of an edge changes the size,
// in places of 8 (spec 11.2). The block is shown in the rectangle `VIEW`, at the largest whole zoom that holds it.

const VIEW: Rect = Rect { min: Pos2::new(0.0, 0.0), max: Pos2::new(600.0, 400.0) };

/// The block of `g`, as the view shows it, in a drawing that holds it.
fn own_block(sections: &str) -> Arc<Drawing> {
    let callee = format!("{BLOCK_CALLEE}\nterminals {{\n{sections}}}\n");
    let mut names = Interner::new();
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    root.files.push(SourceFile { shown: "g.lcf".to_owned(), content: Content::Bytes(Cow::Owned(callee.into_bytes())) });
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    let own =
        labcraft_diagram::own_block(&checked, 0, &names, &labcraft_diagram::Appearance::default(), &DiagramLimits::default()).expect("the block");
    Arc::new(Drawing { block: Some(Box::new(own)), ..Drawing::default() })
}

/// Where a point of the block, in units, is on the screen.
fn on_view(drawing: &Drawing, unit: Pos2) -> Pos2 {
    let own = own_of(drawing);
    let zoom = enlarged_zoom(&own.drawing, VIEW.size());
    let size = Vec2::new(own.drawing.width as f32, own.drawing.height as f32) / 100.0 * zoom;
    VIEW.center() - size / 2.0 + unit.to_vec2() * zoom
}

/// The box of the block, in units.
fn block_box(drawing: &Drawing) -> Rect {
    let placed = &own_of(drawing).drawing.placed[0];
    Rect::from_min_size(Pos2::new(placed.x as f32, placed.y as f32) / 100.0, Vec2::new(placed.width as f32, placed.height as f32) / 100.0)
}

fn own_of(drawing: &Drawing) -> &labcraft_diagram::OwnBlock {
    drawing.block.as_deref().expect("the block")
}

/// A drag from `from` to `to`, on the screen, over a few frames: what the view asks for.
fn drag_block(own: &Arc<Drawing>, editable: bool, from: Pos2, to: Pos2) -> Vec<BlockIntent> {
    let ctx = context();
    install_fonts(&ctx);
    let mut view = BlockView::new();
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let mut asked = Vec::new();
    let steps = [
        vec![],
        vec![egui::Event::PointerMoved(from), button(from, true)],
        vec![egui::Event::PointerMoved(from + (to - from) / 2.0)],
        vec![egui::Event::PointerMoved(to)],
        vec![egui::Event::PointerMoved(to), button(to, false)],
    ];
    for (step, events) in steps.into_iter().enumerate() {
        let mut raw = input(step as f64 * 0.1);
        raw.events = events;
        let output = ctx.run_ui(raw, |ui| {
            ui.scope_builder(egui::UiBuilder::new().max_rect(VIEW), |ui| asked.extend(view.show(ui, own, Theme::Light, editable)));
        });
        output.drop_without_applying_deltas();
    }
    asked
}

#[test]
fn a_drag_of_the_right_edge_of_the_block_writes_its_top_side() {
    let own = own_block("    top 5\n");
    let block = block_box(&own);
    assert_eq!(block.width(), 48.0);
    // From the middle of the right edge, 16 units right: 64 from the left edge, 64 / 8 - 1 = 7 places.
    let from = on_view(&own, Pos2::new(block.max.x, block.center().y));
    let to = on_view(&own, Pos2::new(block.max.x + 16.0, block.center().y));
    assert_eq!(drag_block(&own, true, from, to), [BlockIntent::Size { top: Some(7), left: None }]);
}

#[test]
fn a_drag_of_the_bottom_edge_stops_at_the_least_size_that_holds_the_lines() {
    // `left 4 z` needs 4 places on the left: dragged up to 8 below the top, the side keeps 4.
    let own = own_block("    left 6\n    left 4 z\n");
    let block = block_box(&own);
    assert_eq!((own_of(&own).left, own_of(&own).least.1), (6, 4));
    let from = on_view(&own, Pos2::new(block.center().x, block.max.y));
    let to = on_view(&own, Pos2::new(block.center().x, block.min.y + 8.0));
    assert_eq!(drag_block(&own, true, from, to), [BlockIntent::Size { top: None, left: Some(4) }]);
}

#[test]
fn a_terminal_dragged_on_the_block_goes_to_a_place_of_a_side() {
    let own = own_block("    top 5\n");
    let block = block_box(&own);
    let x = own_of(&own).drawing.ports.iter().find(|port| port.caption == "x" && port.input).expect("x");
    let from = on_view(&own, Pos2::new(x.x as f32, x.y as f32) / 100.0);
    // On the right edge, 16 down: place 2 of the right side.
    let to = on_view(&own, Pos2::new(block.max.x, block.min.y + 16.0));
    assert_eq!(drag_block(&own, true, from, to), [BlockIntent::Terminal { terminal: "input x".to_owned(), side: "right", place: 2 }]);
}

#[test]
fn a_block_that_the_commands_cannot_change_says_why_and_asks_for_nothing() {
    let mut drawing = (*own_block("    top 5\n")).clone();
    if let Some(own) = drawing.block.as_mut() {
        own.fixed = "kept".to_owned();
    }
    let own = Arc::new(drawing);
    let block = block_box(&own);
    let from = on_view(&own, Pos2::new(block.max.x, block.center().y));
    let to = on_view(&own, Pos2::new(block.max.x + 16.0, block.center().y));
    assert_eq!(drag_block(&own, false, from, to), [BlockIntent::Say(Said::message("kept".to_owned()))]);
}

const ADD: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n}\n";
const MUL_THEN_ADD: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n";

/// The key of the node named `name`.
fn key_of(drawing: &Drawing, name: &str) -> String {
    drawing.placed.iter().find(|placed| placed.name == name).map(|placed| placed.key.clone()).unwrap_or_else(|| panic!("no node {name}"))
}

#[test]
fn an_edit_touches_the_nodes_it_adds_or_changes_and_the_wires_it_adds() {
    let view = ViewState::default();
    let (before, after) = (drawing(ADD, &view), drawing(MUL_THEN_ADD, &view));
    assert!(touched(&before, &drawing(ADD, &view)).is_empty(), "the same file drawn again touches nothing");
    let added = touched(&before, &after);
    assert!(added.nodes.contains(&key_of(&after, "a")), "{added:?}");
    // The wire from `x` now reaches `a`, and a new one leaves `a`.
    let new_wires = after.groups.iter().filter_map(|group| group.wire.as_ref()).filter(|wire| wire.value == "a").count();
    assert!(new_wires >= 1 && added.wires.iter().any(|(value, ..)| value == "a"), "{added:?}");
    // A node added that nothing wires: the free node that the layout moved for it is not touched.
    let lone = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    b = core.not(true)\n    y = core.add(x, 1.0)\n}\n";
    let lone = drawing(lone, &view);
    assert_ne!(
        lone.placed.iter().find(|placed| placed.key == "y").map(|placed| (placed.x, placed.y)),
        Some((before.placed[0].x, before.placed[0].y))
    );
    assert_eq!(touched(&before, &lone).nodes, [key_of(&lone, "b")]);
    // A constant set: its node changes, no wire is new.
    let set = touched(&before, &drawing(&ADD.replace("1.0", "2.5"), &view));
    assert!(!set.nodes.is_empty() && set.wires.is_empty(), "{set:?}");
}

/// A node moved in an arm moves the rest of the drawing on the canvas (#724): a wire with waypoints in the frame around it,
/// which the edit did not touch, is not highlighted.
#[test]
fn a_move_in_an_arm_does_not_touch_the_waypoints_of_the_frame_around() {
    let view = ViewState::default();
    let place = |drawing: &Drawing, name: &str, by: i64| {
        let at = drawing.placed.iter().position(|placed| placed.name == name).unwrap();
        let (x, y) = drawing.in_frame(at).unwrap();
        format!("    node {name} at ({}, {})\n", x / 100, y / 100 + by)
    };
    let drawn = |layout: &str| {
        drawing(
            &format!(
                "labcraft 1\n\nuse core\n\nfn main(a: f64, c: bool, err: error = none) -> (y: f64, z: f64, err: error) {{\n    \
                 v = core.neg(a)\n    err = loop carry e = err {{\n        next e = e\n        until true\n    }}\n    \
                 y = match c {{\n        true => {{\n            t = core.abs(a)\n            yield t\n        }}\n        _ => yield a\n    }}\n    \
                 z = core.abs(v)\n}}\n{layout}"
            ),
            &view,
        )
    };
    // The loop, fixed, holds the chain in its frame (notation 2.1): the `match` over it rises when it grows.
    let free = drawn("");
    let fixed = ["err", "v", "z"].map(|name| place(&free, name, 0)).concat();
    let layout = |t: &str| format!("\nlayout {{\n{fixed}{t}    wire v -> z via (200, 10) (240, 10)\n}}\n");
    let before = drawn(&layout(""));
    let after = drawn(&layout(&place(&before, "t", 64)));
    let origin = after.bodies[0].origin.1 - before.bodies[0].origin.1;
    assert_ne!(origin, labcraft_diagram::shift_between(&before, &after).1, "the frame around moves on the canvas");
    let found = touched(&before, &after);
    assert!(found.nodes.contains(&key_of(&after, "t")), "{found:?}");
    assert!(!found.wires.iter().any(|(value, ..)| value == "v"), "{found:?}");
}

#[test]
fn a_highlight_paints_over_the_drawing_then_goes() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let view = ViewState::default();
    let before = drawing(ADD, &view);
    canvas.set_drawing(before.clone(), false);
    frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    let after = drawing(MUL_THEN_ADD, &view);
    canvas.set_drawing(after.clone(), false);
    let (plain, _) = frame(&ctx, &mut canvas, &Shown::default(), input(1.0));
    canvas.highlight(touched(&before, &after), 1.0);
    let (lit, _) = frame(&ctx, &mut canvas, &Shown::default(), input(1.1));
    assert!(lit.len() > plain.len(), "{} shapes, {} without", lit.len(), plain.len());
    assert!(canvas.highlighted().is_some());
    frame(&ctx, &mut canvas, &Shown::default(), input(1.0 + HIGHLIGHT_SECONDS));
    assert!(canvas.highlighted().is_none(), "over after its time");
}

#[test]
fn a_highlight_fades_at_its_end_unless_motion_is_reduced() {
    let highlight = touched::Highlight::new(Touched::default(), 10.0);
    assert_eq!(highlight.strength(10.5, false), Some(1.0));
    assert!(highlight.strength(10.0 + HIGHLIGHT_SECONDS - 0.1, false).is_some_and(|strength| strength < 0.5));
    assert_eq!(highlight.strength(10.0 + HIGHLIGHT_SECONDS - 0.1, true), Some(1.0));
    assert_eq!(highlight.strength(10.0 + HIGHLIGHT_SECONDS, false), None);
    assert_eq!(highlight.strength(9.0, false), None);
    // No frame is asked for until it starts to fade, but while it glides.
    let wait = |now, gliding, reduced| highlight.next_change(now, gliding, reduced).as_secs_f64();
    assert!((wait(10.5, false, false) - (HIGHLIGHT_SECONDS - 0.6 - 0.5)).abs() < 1e-9);
    assert_eq!(wait(10.5, true, false), 0.0);
    assert_eq!(wait(10.0 + HIGHLIGHT_SECONDS - 0.1, false, false), 0.0);
    assert!((wait(10.5, false, true) - (HIGHLIGHT_SECONDS - 0.5)).abs() < 1e-9, "with reduced motion, at its end");
}

/// `main` of a bench, over the functions of `labcraft-dev` that it calls: `dmm` opens, `raw` reads, `#close` closes, on the
/// error chain, then `last`, then `layout`.
fn bench(last: &str, layout: &str) -> Arc<Drawing> {
    let dev =
        |name: &str, signature: &str| format!("labcraft 1\n\nextern rust(crate: \"labcraft-dev\", function: \"{name}\")\nfn {name}{signature}\n");
    let (open, query, close) = (
        dev("open", "(resource: string, err: error = none) -> (session: session, err: error)"),
        dev("query_f64", "(session: session, command: string, err: error = none) -> (value: f64, session: session, err: error)"),
        dev("close", "(session: session, err: error = none) -> (err: error)"),
    );
    let main = format!(
        "labcraft 1\n\nuse core\nuse dev\n\nfn main(resource: string, err: error = none) -> (value: f64, err: error) {{\n    \
         dmm, e1 = dev.open(resource, err: err)\n    raw, dmm2, e2 = dev.query_f64(dmm, \"MEAS:VOLT:DC?\", err: e1)\n    \
         #close: e3 = dev.close(dmm2, err: e2)\n{last}    err = e3\n}}\n{layout}"
    );
    let files = [
        ("main.lcf", main.as_str()),
        ("dev/session.lct", "labcraft 1\n\ntype session = opaque\n"),
        ("dev/open.lcf", open.as_str()),
        ("dev/query_f64.lcf", query.as_str()),
        ("dev/close.lcf", close.as_str()),
    ];
    drawing_of(&files, &ViewState::default())
}

/// Where the node `key` of `drawing` is on the screen of `canvas`, in hundredths of a point of the screen, so that a
/// rounding of the last bit does not count.
fn on_screen(canvas: &Canvas, drawing: &Drawing, key: &str) -> Vec2 {
    let (zoom, origin) = canvas.viewport();
    let placed = drawing.placed.iter().find(|placed| placed.key == key).unwrap();
    (((Vec2::new(placed.x as f32, placed.y as f32) / 100.0 - origin) * zoom) * 100.0).round()
}

/// A line that grows the placement upward moves the whole drawing down: the canvas scrolls by as much, so that the
/// nodes stay where they were on the screen (#266, notation 2.1).
#[test]
fn a_placement_that_grows_upward_keeps_the_nodes_still_on_the_screen() {
    let before = bench("    value = core.abs(raw)\n", "");
    let after = bench("    probe = core.select(true, raw, raw)\n    value = core.abs(probe)\n", "");
    let ctx = context();
    let mut canvas = Canvas::new();
    canvas.set_drawing(before.clone(), true);
    frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    // `e3` is the output of the node `#close`.
    let keys = ["dmm", "raw", "#close"];
    let was: Vec<Vec2> = keys.iter().map(|key| on_screen(&canvas, &before, key)).collect();
    let moved = |key: &str| {
        let [old, new] = [&before, &after].map(|drawing| drawing.placed.iter().find(|placed| placed.key == key).map(|placed| placed.y));
        old != new
    };
    assert!(keys.iter().all(|key| moved(key)), "the drawing moved down");
    canvas.set_drawing(after.clone(), true);
    let now: Vec<Vec2> = keys.iter().map(|key| on_screen(&canvas, &after, key)).collect();
    // Each at the same height on the screen; `#close` alone moves across, one column on, since the probe takes one.
    assert_eq!(was.iter().map(|at| at.y).collect::<Vec<_>>(), now.iter().map(|at| at.y).collect::<Vec<_>>());
    assert_eq!(was[..2], now[..2]);
}

/// The first node of the error chain moved down: the axis of the frame of the function goes through it (notation 2.1), so
/// the whole drawing follows it, and the canvas follows the frame: the node is on the screen where it was dropped, and the
/// rest of the drawing moves with it (decision of the owner, 2026-12-17, #755).
#[test]
fn the_first_node_of_the_chain_moved_is_on_the_screen_where_it_was_dropped() {
    let before = bench("    value = core.abs(raw)\n", "");
    let at = before.placed.iter().position(|placed| placed.key == "dmm").unwrap();
    let (x, y) = before.in_frame(at).unwrap();
    let after = bench("    value = core.abs(raw)\n", &format!("\nlayout {{\n    node dmm at ({}, {})\n}}\n", x / 100, y / 100 + 16));
    let ctx = context();
    let mut canvas = Canvas::new();
    canvas.set_drawing(before.clone(), true);
    frame(&ctx, &mut canvas, &Shown::default(), input(0.0));
    let (zoom, _) = canvas.viewport();
    let was = ["dmm", "raw"].map(|key| on_screen(&canvas, &before, key));
    let down = |key: &str| {
        let [old, new] = [&before, &after].map(|drawing| drawing.placed.iter().find(|placed| placed.key == key).unwrap().y);
        new - old
    };
    assert_eq!(down("raw"), down("dmm"), "the chain follows its first node");
    canvas.set_drawing(after.clone(), true);
    let now = ["dmm", "raw"].map(|key| on_screen(&canvas, &after, key));
    let dropped = Vec2::new(0.0, (16.0 * zoom * 100.0).round());
    assert_eq!(now, [was[0] + dropped, was[1] + dropped], "where it was dropped, the chain with it");
}

#[test]
fn the_ghost_of_a_drop_from_the_palette_is_at_the_pointer_in_every_frame() {
    let listed = insertion::Listed { name: "core.sub".to_owned(), library: "core".to_owned(), kind: "function".to_owned(), ..Default::default() };
    let catalog = Arc::new(insertion::Catalog::new(&[listed]));
    let call = catalog.entries[0].call.clone();
    // The body of the function and the loop `n` of `COUNT`; the arm `1` of the `match` of `ARMS`, shown in its tabs.
    let arm_shown = Shown { arms: HashMap::from([("y".to_owned(), 1)]), ..Shown::default() };
    let cases =
        [(COUNT, Shown::default(), "", None, None), (COUNT, Shown::default(), "", Some("n"), None), (ARMS, arm_shown, "1", Some("y"), Some("1"))];
    for (text, shown, arm, inside, arm_found) in cases {
        // A context for each, since time starts again at 0.
        let ctx = context();
        let mut canvas = Canvas::new();
        let drawn = drawing(text, &ViewState::default());
        canvas.set_drawing(drawn.clone(), false);
        // The first frame installs the fonts.
        frame(&ctx, &mut canvas, &shown, input(0.0));
        let body = match inside {
            None => 0,
            Some(_) => drawn.bodies.iter().position(|body| body.owner.is_some() && body.arm == arm).unwrap(),
        };
        // A point on the grid of that body, 16 units right and down of its origin: the ghost is centred under it, on the
        // grid (notation 2.5, "The ghost of an insertion").
        let origin = drawn.bodies[body].origin;
        let unit = Vec2::new(origin.0 as f32, origin.1 as f32) / 100.0 + Vec2::new(16.0, 16.0);
        let (zoom, view) = canvas.viewport();
        let pointer = canvas.rect.min + (unit - view) * zoom;
        let found = canvas.frame_at(&shown, pointer).unwrap().0;
        assert_eq!((found.inside.as_deref(), found.arm.as_deref()), (inside, arm_found), "body {body}");
        egui::DragAndDrop::set_payload(&ctx, Dragged::new(catalog.clone(), 0));
        let (painted, _, _) = frame_shown(&ctx, &mut canvas, 0.2, vec![egui::Event::PointerMoved(pointer)], &shown);
        let centre = painted
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Painted::Text(text) if text.galley.job.text == call => Some(text.pos + text.galley.size() / 2.0),
                _ => None,
            })
            .unwrap();
        // Centred under the pointer, then its corner on the grid of 8 of that body: the pointer is 16 units right and
        // down of the origin, so the corner goes to the nearest point of the grid to (16 - 48, 16 - 20) = (-32, -4),
        // (-32, -8) (a half rounds away from zero), and the centre to (16, 12).
        let expected = canvas.rect.min + (Vec2::new(origin.0 as f32, origin.1 as f32) / 100.0 + Vec2::new(16.0, 12.0) - view) * zoom;
        assert!((centre - expected).length() < 1.0, "body {body}: ghost centred at {centre:?}, expected {expected:?}");
        egui::DragAndDrop::clear_payload(&ctx);
    }
}

/// Every shape painted, those of a `Shape::Vec` (a dashed line) one by one.
fn leaves(painted: &[ClippedShape]) -> Vec<Painted> {
    fn walk(shape: &Painted, out: &mut Vec<Painted>) {
        match shape {
            Painted::Vec(shapes) => shapes.iter().for_each(|shape| walk(shape, out)),
            other => out.push(other.clone()),
        }
    }
    let mut out = Vec::new();
    painted.iter().for_each(|clipped| walk(&clipped.shape, &mut out));
    out
}

/// `main.lcf` drawn among `files`, and one call of `call` alone as `functions.block` gives it for the ghost of a drag from
/// the palette (`labcraft_diagram::call_block`), in `view`.
fn drawing_and_block(files: &[(&str, &str)], call: &str, view: &ViewState) -> (Arc<Drawing>, labcraft_diagram::CallBlock) {
    let mut names = Interner::new();
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    for (shown, text) in files {
        root.files.push(SourceFile { shown: (*shown).to_owned(), content: Content::Bytes(Cow::Owned(text.as_bytes().to_vec())) });
    }
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    let main = checked.files.iter().position(|file| file.shown == "main.lcf").unwrap();
    let Drawn::Drawing(drawing) = draw(&checked, main, &names, view, &DiagramLimits::default()) else { panic!("not drawn") };
    let block = labcraft_diagram::call_block(&checked, main, &names, call, view, &DiagramLimits::default()).unwrap();
    (Arc::new(drawing), block)
}

/// The entry of `core.add` as `functions.list` gives it.
fn add_listed() -> insertion::Listed {
    let number = serde_json::json!({ "variable": "T", "bound": "Number" });
    let typed = serde_json::json!({
        "inputs": [
            { "name": "a", "type": "T", "fit": number, "required": true },
            { "name": "b", "type": "T", "fit": number, "required": true },
        ],
        "outputs": [{ "name": "result", "type": "T", "fit": number }],
    });
    insertion::Listed {
        name: "core.add".to_owned(),
        library: "core".to_owned(),
        kind: "function".to_owned(),
        signature: "fn core.add<T: Number>(a: T, b: T) -> (result: T)".to_owned(),
        file: None,
        typed: serde_json::from_value(typed).unwrap(),
    }
}

/// The ghost of a drop from the palette is the block of the function (notation 2.5, "The ghost of an insertion"), on the
/// grid, and over a wire that takes it, the wire lit, the input that receives it and the output that carries it on
/// ringed, and the required input left unwired a hole; the drop is `node.add` with `into`.
///
/// By hand, from the documents rather than the output: `core.add` (libs/core/add.lcf) writes `top 1` and `left 3`, so its
/// compact block is (1 + 1) × 8 = 16 wide and (3 + 1) × 8 = 32 high (spec 11.2, notation 3.2); `a` on place 1 of the left
/// side, 8 under its corner; `b` on the last, 24 under it; `result` in the middle of the right side, at (16, 16). A drop
/// on the wire `x -> …` of an `f64` puts `x` into `a`, the first input that takes it, and gives `result` back, the first
/// output that gives it (commands.md 9.2, `node.add` `into`); `b` stays unwired, a hole: the pill `?` where a constant
/// would sit (notation 2.5, 4), its right end one step of the grid, 8, before the dot of its terminal, which is 6 across
/// (`node.terminal`), so 3 + 8 = 11 left of the terminal, and `node.constant_height` = 12 high, with its line to the
/// terminal (2.7). A ring hugs its terminal:
/// the radius of its dot, 3, at the zoom, and 2.5 points more. The block is centred under the pointer, then its corner on
/// the grid of 8 of the frame, which is where the drop puts the node (`at`).
#[test]
fn the_ghost_of_a_drop_from_the_palette_is_the_block_with_the_insertion_marked() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n";
    let (drawn, block) = drawing_and_block(&[("main.lcf", text)], "core.add", &ViewState::default());
    let placed = &block.drawing.placed[0];
    assert_eq!((placed.width, placed.height), (1600, 3200), "the size of its compact block");
    let catalog = Arc::new(insertion::Catalog::new(&[add_listed()]));
    let ctx = context();
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    let shown = Shown { into_wire: true, ..Shown::default() };
    frame(&ctx, &mut canvas, &shown, input(0.0));
    let (zoom, view) = canvas.viewport();
    // A point on the wire of `x`, half way along its first segment.
    let wire = drawn.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.value == "x")).unwrap();
    let path = &drawn.groups[wire].wire.as_ref().unwrap().readers[0].1;
    let on_wire = Vec2::new((path[0].0 + path[1].0) as f32, (path[0].1 + path[1].1) as f32) / 200.0;
    let pointer = canvas.rect.min + (on_wire - view) * zoom;
    let dragged = Dragged::new(catalog.clone(), 0);
    let _ = dragged.block.set(block.clone());
    egui::DragAndDrop::set_payload(&ctx, dragged);
    let (painted, _, _) = frame_shown(&ctx, &mut canvas, 0.2, vec![egui::Event::PointerMoved(pointer)], &shown);
    let select = Theme::Light.color("select.stroke");
    // The dashed outline of the block: the segments of 2 in `select.stroke`, 16 × 32 at the zoom.
    let outline = leaves(&painted)
        .iter()
        .filter_map(|shape| match shape {
            Painted::LineSegment { points, stroke } if stroke.width == 2.0 && stroke.color == select => {
                Some(Rect::from_two_pos(points[0], points[1]))
            }
            _ => None,
        })
        .reduce(|a, b| a.union(b))
        .unwrap();
    assert!((outline.size() - Vec2::new(16.0, 32.0) * zoom).length() < 0.5, "{outline:?}");
    let corner = outline.min;
    // Under the pointer: its centre within half a step of the grid of it, so the wire runs through the block.
    let off = (outline.center() - pointer) / zoom;
    assert!(off.x.abs() <= 4.0 && off.y.abs() <= 4.0, "the ghost is {off:?} off the pointer");
    // On the grid of 8 of the body of the function.
    let origin = drawn.bodies[0].origin;
    let unit = (corner - canvas.rect.min) / zoom + view - Vec2::new(origin.0 as f32, origin.1 as f32) / 100.0;
    for along in [unit.x, unit.y] {
        assert!((along / 8.0 - (along / 8.0).round()).abs() < 0.01, "{unit:?} is not on the grid");
    }
    // The wire lit: a line of 2 in `select.stroke` along it.
    let lit = painted.iter().any(|clipped| matches!(&clipped.shape, Painted::Path(path) if path.stroke.color == egui::epaint::ColorMode::Solid(select) && path.stroke.width == 2.0));
    assert!(lit, "the wire is lit");
    // `a` and `result` ringed, solid, thin, hugging their dots; the hole of `b`, a pill `?` 11 left of its terminal.
    let rings: Vec<Pos2> = painted
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Painted::Circle(circle) if circle.stroke.color == select && circle.fill == egui::Color32::TRANSPARENT => {
                assert!((circle.radius - (3.0 * zoom + 2.5)).abs() < 0.01 && circle.stroke.width == 1.0, "{circle:?}");
                Some(circle.center)
            }
            _ => None,
        })
        .collect();
    let near = |found: &[Pos2], expected: Pos2| found.iter().any(|at| (*at - expected).length() < 0.5);
    for expected in [corner + Vec2::new(0.0, 8.0) * zoom, corner + Vec2::new(16.0, 16.0) * zoom] {
        assert!(near(&rings, expected), "a ring at {expected:?}: {rings:?}");
    }
    assert_eq!(rings.len(), 2, "{rings:?}");
    // Not the `?` of the input of the function, which has no default, in grey.
    let muted = Theme::Light.color("ink.muted");
    let is_muted = |text: &egui::epaint::TextShape| text.galley.job.sections.iter().all(|section| section.format.color == muted);
    let holes: Vec<Pos2> = painted
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Painted::Text(text) if text.galley.job.text == "?" && !is_muted(text) => Some(text.pos + text.galley.size() / 2.0),
            _ => None,
        })
        .collect();
    assert_eq!(holes.len(), 1, "{holes:?}");
    let b = corner + Vec2::new(0.0, 24.0) * zoom;
    assert!((holes[0].y - b.y).abs() < 1.0 && holes[0].x < b.x - 11.0 * zoom, "{holes:?}");
    // Its outline, dashed and thin, in `select.stroke`, and its line, tessellated as the canvas paints a drawing: the line
    // ends on the edge of the terminal, 3 left of its centre; the box is 12 high, around its `?`.
    let pill = leaves(&painted)
        .iter()
        .filter_map(|shape| match shape {
            Painted::Mesh(mesh) => mesh
                .vertices
                .iter()
                .filter(|vertex| vertex.color == select)
                .map(|vertex| Rect::from_min_max(vertex.pos, vertex.pos))
                .reduce(|a, b| a.union(b)),
            _ => None,
        })
        .reduce(|a, b| a.union(b))
        .unwrap();
    // Within a point: the tessellator puts a thin line on the middle of a pixel.
    assert!((pill.max.x - (b.x - 3.0 * zoom)).abs() <= 1.0 && (pill.height() - 12.0 * zoom).abs() <= 1.5, "{pill:?}, terminal {b:?}");
    assert!(pill.contains(holes[0]), "{pill:?} around {holes:?}");
    // Released there: `node.add` with `into`, the wire of `x`, the node where the ghost shows it.
    let release = egui::Event::PointerButton { pos: pointer, button: egui::PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE };
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.4, vec![release], &shown);
    let dropped = intents.iter().find_map(|intent| match intent {
        Intent::Drop { call, into, at, .. } => Some((call.clone(), into.clone(), *at)),
        _ => None,
    });
    let (call, into, at) = dropped.unwrap();
    assert_eq!(call, "core.add");
    assert_eq!((at.0 as f32, at.1 as f32), (unit.x.round(), unit.y.round()), "the drop puts the node where its ghost is");
    assert!(into.as_deref().is_some_and(|into| into.starts_with("x ->")), "{into:?}");
}

/// Until the host has the block of the function dragged, the ghost is a dashed box of the size of a small node, and the
/// frame goes on without it; the frame after the reply draws the block instead. Off a wire, no ring and no hole.
#[test]
fn the_ghost_is_a_box_until_the_block_comes_and_the_frame_does_not_wait() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n";
    let (drawn, block) = drawing_and_block(&[("main.lcf", text)], "core.add", &ViewState::default());
    let catalog = Arc::new(insertion::Catalog::new(&[add_listed()]));
    let ctx = context();
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    let shown = Shown { into_wire: true, ..Shown::default() };
    frame(&ctx, &mut canvas, &shown, input(0.0));
    let (zoom, view) = canvas.viewport();
    // Far below the function, on no wire.
    let unit = Vec2::new(16.0, drawn.height as f32 / 100.0 + 200.0);
    let pointer = canvas.rect.min + (unit - view) * zoom;
    let dragged = Dragged::new(catalog.clone(), 0);
    let cell = dragged.block.clone();
    egui::DragAndDrop::set_payload(&ctx, dragged);
    let select = Theme::Light.color("select.stroke");
    let outline = |painted: &[ClippedShape]| {
        leaves(painted)
            .iter()
            .filter_map(|shape| match shape {
                Painted::LineSegment { points, stroke } if stroke.width == 2.0 && stroke.color == select => {
                    Some(Rect::from_two_pos(points[0], points[1]))
                }
                _ => None,
            })
            .reduce(|a, b| a.union(b))
    };
    let (painted, _, _) = frame_shown(&ctx, &mut canvas, 0.2, vec![egui::Event::PointerMoved(pointer)], &shown);
    let boxed = outline(&painted).unwrap();
    assert!((boxed.size() - Vec2::new(GHOST.0, GHOST.1) * zoom).length() < 0.5, "{boxed:?}");
    assert!(texts(&painted).iter().any(|text| text == "core.add"), "the box says what it calls");
    // The reply comes: the next frame draws the block, 16 × 32, with nothing ringed off a wire.
    let _ = cell.set(block);
    let (painted, _, _) = frame_shown(&ctx, &mut canvas, 0.3, vec![egui::Event::PointerMoved(pointer)], &shown);
    let boxed = outline(&painted).unwrap();
    assert!((boxed.size() - Vec2::new(16.0, 32.0) * zoom).length() < 0.5, "{boxed:?}");
    let rings = painted.iter().filter(|clipped| matches!(&clipped.shape, Painted::Circle(circle) if circle.stroke.color == select)).count();
    assert_eq!(rings, 0);
    // That of the input of the function, which has no default.
    assert_eq!(texts(&painted).iter().filter(|text| *text == "?").count(), 1, "no hole off a wire");
    egui::DragAndDrop::clear_payload(&ctx);
}

/// With the setting that shows every node in standard view, the ghost has the form of a standard node, as the node will
/// once dropped: at least `standard.width`, 112, wide (notation 10).
#[test]
fn the_ghost_follows_the_standard_view_everywhere() {
    let text = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.abs(x)\n}\n";
    let standard = ViewState { standard_everywhere: true, ..ViewState::default() };
    let (_, block) = drawing_and_block(&[("main.lcf", text)], "core.add", &standard);
    assert!(block.drawing.placed[0].width >= 11_200, "{}", block.drawing.placed[0].width);
    let (_, compact) = drawing_and_block(&[("main.lcf", text)], "core.add", &ViewState::default());
    assert_eq!(compact.drawing.placed[0].width, 1600);
}

/// A `match` in tabs: the zone that takes the structure ends at the bottom of the row of tabs, not at the top of the arm
/// shown, and a press on a wire of the arm takes the wire. Only its band lights up (`band_height`), not its tabs.
///
/// By hand, from the layout (visual notation 5.2, `style`): the row of tabs starts `frame.header` = 24 under the top of
/// the box, and the tabs stand at the bottom of it, `tabs.row` = 24 high, so the tabs end 24 + 24 = 48 units under the
/// top, whatever the arm; the frame of the arm starts at `frame.header + tabs.row + frame.pad` = 24 + 24 + 16 = 64 under the top of
/// the box, 16 units under the tabs, and the box of the structure starts at 56, so the tabs end at 104 and the arm at
/// 120.
#[test]
fn the_header_of_a_match_in_tabs_ends_under_its_tabs() {
    let tabs = drawing(ARMS, &ViewState { tabs: true, ..ViewState::default() });
    let index = crate::select::Index::of(&tabs);
    let groups: Vec<usize> = (0..tabs.groups.len()).collect();
    let shown = |within: Option<usize>| within.is_none() || within == Some(0);
    let structure = tabs.placed.iter().position(|found| !found.holds.is_empty()).unwrap();
    let top = tabs.placed[structure].y as f32 / 100.0;
    assert_eq!(top, 56.0);
    assert_eq!(crate::band_height(), 24.0);
    // The first body, the arm shown: its frame starts under the tabs.
    let arm = crate::select::body_rect(&tabs, tabs.placed[structure].holds[0]).unwrap();
    assert_eq!(arm.min.y, 120.0);
    let x = arm.center().x;
    // In the row of tabs, the structure; under it and above the arm, canvas; in the arm, a wire.
    assert_eq!(crate::select::node_at(&tabs, &index, Pos2::new(x, top + 30.0), &shown), Some(structure));
    assert_eq!(crate::select::node_at(&tabs, &index, Pos2::new(x, arm.min.y - 10.0), &shown), None);
    assert_eq!(crate::select::node_at(&tabs, &index, Pos2::new(x, arm.min.y + 4.0), &shown), None);
    // The strip between the tabs (104) and the frame of the arm (120) is canvas of the arm shown, for a rectangle and a
    // quick insertion too: `frame_at` gives the arm, not the function (on main it gave 0 there).
    let body = tabs.placed[structure].holds[0];
    let tabs_bottom = top + 48.0;
    assert_eq!(tabs_bottom, 104.0);
    for y in [tabs_bottom + 1.0, arm.min.y - 1.0] {
        assert_eq!(crate::select::frame_at(&tabs, &index, Pos2::new(x, y), &shown), body);
    }
    // Above the tabs bottom, in the row of tabs, it is still the function.
    assert_eq!(crate::select::frame_at(&tabs, &index, Pos2::new(x, tabs_bottom - 1.0), &shown), 0);
    let wire = tabs.groups.iter().position(|group| group.within == Some(0) && group.wire.is_some()).unwrap();
    let on_wire = Pos2::new(x, 156.0);
    assert_eq!(crate::select::hit(&tabs, &index, &groups, on_wire, 4.0, &shown), Some(crate::select::Hit::Wire(wire)));
}

// Opening the function that a call names (notation 2.6, #330): a double click on the body of a call to a function of the
// project asks the host to show it; a pill, a terminal and a node that is no such call keep their own gestures.

/// A double click at `at`: two presses 0.15 s apart, what the gestures asked for.
fn double_click(ctx: &egui::Context, canvas: &mut Canvas, at: Pos2, time: f64) -> Vec<Intent> {
    let mut intents = click_with(ctx, canvas, at, time, egui::Modifiers::NONE, &Shown::default()).1;
    intents.extend(click_with(ctx, canvas, at, time + 0.15, egui::Modifiers::NONE, &Shown::default()).1);
    intents
}

fn canvas_of(drawn: &Arc<Drawing>) -> (egui::Context, Canvas) {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    frame_with(&ctx, &mut canvas, 0.0, Vec::new());
    (ctx, canvas)
}

#[test]
fn a_double_click_on_the_body_of_a_call_to_a_function_of_the_project_asks_to_open_it() {
    let drawn = drawing_of(&[("main.lcf", BLOCK_MAIN), ("g.lcf", BLOCK_CALLEE)], &ViewState::default());
    let call = drawn.placed.iter().find(|node| node.name == "r").expect("the call");
    assert_eq!(call.opens, "g");
    let (ctx, mut canvas) = canvas_of(&drawn);
    let intents = double_click(&ctx, &mut canvas, centre_of(&drawn, "r"), 0.2);
    assert!(intents.contains(&Intent::Open { function: "g".to_owned() }), "{intents:?}");
    assert!(!canvas.field_open(), "no field");
}

/// Notation 2.7 (#378): a double-click on the glyph of a `core.with_unit` or a `core.unitless`, with a unit or without
/// one, asks for the list of the units of that node; on its terminal, or on another primitive, it does not. The list of a
/// node that quick insertion added opens below its block.
#[test]
fn a_double_click_on_the_glyph_of_a_unit_asks_for_the_list_of_the_units() {
    let text = "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (y: f64[V], u: f64, z: f64, w: f64) {\n    y = core.with_unit(a, [V])\n    u = core.unitless(y, [V])\n    z = core.abs(a)\n    w = core.with_unit(a)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let picks = |intents: &[Intent]| -> Vec<String> {
        intents.iter().filter_map(|intent| if let Intent::PickUnit { node } = intent { Some(node.clone()) } else { None }).collect()
    };
    for node in ["y", "u", "w"] {
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = double_click(&ctx, &mut canvas, centre_of(&drawn, node), 0.2);
        assert_eq!(picks(&intents), [node], "{intents:?}");
        assert!(!canvas.field_open(), "no field");
    }
    let (ctx, mut canvas) = canvas_of(&drawn);
    assert!(picks(&double_click(&ctx, &mut canvas, centre_of(&drawn, "z"), 0.2)).is_empty());
    let (ctx, mut canvas) = canvas_of(&drawn);
    assert!(picks(&double_click(&ctx, &mut canvas, port_of(&drawn, "y.x", true), 0.2)).is_empty());
    // Below the block of the node: the list follows it on the screen.
    let (_, canvas) = canvas_of(&drawn);
    let below = canvas.unit_list_at("w").expect("w is drawn");
    let w = drawn.placed.iter().find(|placed| placed.name == "w").unwrap();
    let bottom = canvas.screen_of(Pos2::new(w.x as f32, (w.y + w.height) as f32) / 100.0);
    assert!(below.y >= bottom.y, "{below:?} below {bottom:?}");
    assert_eq!((canvas.unit_list_at("z"), canvas.unit_list_at("gone")), (None, None));
    // A node whose call gives its unit gets no list on insertion (#833): one inserted from a wire that wrote it.
    let written = ["y", "u", "w", "z", "gone"].map(|node| canvas.unit_written(node));
    assert_eq!(written, [true, true, false, false, false]);
}

/// Notation 2.6 (decision of the owner, 2026-12-20, #741): the menu of a `core.with_unit` or a `core.unitless` has "Unit…",
/// the list of the double-click, in place of "Type…"; "Remove the types" stays on a call that writes some. Another generic
/// call keeps "Type…", with "Remove the types", greyed when it writes none.
#[test]
fn the_menu_of_a_unit_says_unit_and_not_type() {
    let text = "labcraft 1\n\nuse core\n\nfn main(a: f64) -> (y: f64[V], u: f64, z: f64) {\n    y = core.with_unit(a, [V])\n    u = core.unitless<f64[V]>(y, [V])\n    z = core.abs(a)\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let menu = |node: &str| {
        let (ctx, mut canvas) = canvas_of(&drawn);
        right_click(&ctx, &mut canvas, centre_of(&drawn, node), 0.1);
        let (shapes, _) = frame_with(&ctx, &mut canvas, 0.3, Vec::new());
        let intents = painted_at(&shapes, "Unit")
            .first()
            .map(|&at| click_with(&ctx, &mut canvas, at + Vec2::splat(4.0), 0.4, egui::Modifiers::NONE, &Shown::default()).1);
        let entries: Vec<String> = texts(&shapes).into_iter().filter(|text| ["Unit", "Type", "RemoveTypes"].contains(&text.as_str())).collect();
        (entries, intents.unwrap_or_default())
    };
    let (entries, intents) = menu("y");
    assert_eq!(entries, ["Unit"]);
    assert!(intents.contains(&Intent::PickUnit { node: "y".to_owned() }), "{intents:?}");
    assert_eq!(menu("u").0, ["Unit", "RemoveTypes"]);
    assert_eq!(menu("z").0, ["Type", "RemoveTypes"]);
}

#[test]
fn a_double_click_on_a_terminal_or_a_primitive_opens_nothing() {
    let drawn = drawing_of(&[("main.lcf", BLOCK_MAIN), ("g.lcf", BLOCK_CALLEE)], &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    // On the terminal `x` of the call: its own gestures.
    let intents = double_click(&ctx, &mut canvas, port_of(&drawn, "r.x", true), 0.2);
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Open { .. })), "{intents:?}");
    // A call to a primitive has nothing to open.
    let drawn = drawing(WIRED, &ViewState::default());
    assert!(drawn.placed.iter().all(|node| node.opens.is_empty()), "core.add and core.mul are primitives");
    let (ctx, mut canvas) = canvas_of(&drawn);
    let intents = double_click(&ctx, &mut canvas, centre_of(&drawn, "a"), 0.2);
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Open { .. })), "{intents:?}");
}

#[test]
fn a_double_click_on_a_pill_of_a_call_opens_its_field_not_the_function() {
    let main = "labcraft 1

fn main(a: f64) -> (r: i64) {
    r = g(a, 2.0, a)
}
";
    for view in [ViewState::default(), ViewState { standard_everywhere: true, ..ViewState::default() }] {
        let drawn = drawing_of(&[("main.lcf", main), ("g.lcf", BLOCK_CALLEE)], &view);
        let placed = drawn.placed.iter().position(|node| node.name == "r").expect("the call");
        // Its body, in either view, opens the function.
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = double_click(&ctx, &mut canvas, centre_of(&drawn, "r"), 0.2);
        assert!(intents.contains(&Intent::Open { function: "g".to_owned() }), "{intents:?}");
        // Its pill, at its terminal, opens its field.
        assert!(
            drawn.ports.iter().any(|port| port.placed == Some(placed) && port.literal == "2.0" && port.constant.is_some()),
            "the pill of the constant"
        );
        let (ctx, mut canvas) = canvas_of(&drawn);
        let intents = double_click(&ctx, &mut canvas, port_of(&drawn, "r.y", true), 0.2);
        assert!(!intents.iter().any(|intent| matches!(intent, Intent::Open { .. })), "{intents:?}");
        assert!(
            matches!(canvas.field.as_ref().map(|field| &field.kind), Some(FieldKind::Constant { to, .. }) if to == "r.y"),
            "the field of the pill: {:?}",
            canvas.field.as_ref().map(|field| field.kind.clone())
        );
    }
}

#[test]
fn a_call_to_a_function_of_a_library_of_the_folder_opens_it_by_its_qualified_name() {
    let main = "labcraft 1\n\nuse dev\n\nfn main(a: f64) -> (r: i64) {\n    r = dev.g(a, a, a)\n}\n";
    let drawn = drawing_of(&[("main.lcf", main), ("dev/g.lcf", BLOCK_CALLEE)], &ViewState::default());
    let call = drawn.placed.iter().find(|node| node.name == "r").expect("the call");
    assert_eq!(call.opens, "dev.g");
}

/// The height `y`, in units on the canvas, from the origin of the structure `name`, on the grid of 8 and 12 above its bottom: that of an output
/// dropped there with nothing near.
fn height_on_the_grid(drawing: &Drawing, name: &str, y: f32) -> i64 {
    let node = drawing.placed.iter().find(|node| node.name == name).expect("the structure");
    let origin = node.corner().1;
    let lowest = ((node.y + node.height - origin) / 100 - 12) / 8 * 8;
    // Half way between two places, the higher one.
    (((y - origin as f32 / 100.0) / 8.0 - 0.5).ceil() as i64 * 8).min(lowest)
}

/// The middle of the inner right edge of the arm `arm` of a structure that gives nothing, in units: no terminal is there.
fn bare_edge(drawing: &Drawing, arm: &str) -> Pos2 {
    let (index, body) = drawing.bodies.iter().enumerate().find(|(_, body)| body.arm == arm).expect("the arm");
    assert!(!drawing.ports.iter().any(|port| port.frame && port.input && port.body == index), "a terminal on the right of `{arm}`");
    let (x, y, width, height) = body.frame;
    Pos2::new((x + width) as f32 / 100.0, (y + height / 2) as f32 / 100.0)
}

/// Scenario 6 of acceptance-0.8.0.md (#379 before it): a structure that gives nothing shows nothing on its right edge; a wire
/// from a value of an arm dropped on the inner right edge of that arm asks `structure.add_yield` of it, in tabs and unfolded,
/// for a `match` and a `handle` (notation 2.7). The intents are written by hand: the structure is named by its line, `@4`.
#[test]
fn a_wire_dropped_on_the_edge_of_a_structure_that_gives_nothing_adds_its_output() {
    let matching = "labcraft 1\n\nfn main(c: bool) -> () {\n    _ = match c {\n        true => {\n            constant = 1.0\n        }\n        false => {\n        }\n    }\n}\n";
    let handling = "labcraft 1\n\nfn main(e: error) -> () {\n    _ = handle e {\n        ok => {\n            constant = 1.0\n        }\n        _ => {\n        }\n    }\n}\n";
    for (text, arm) in [(matching, "true"), (handling, "ok")] {
        for tabs in [true, false] {
            let drawn = drawing(text, &ViewState { tabs, ..ViewState::default() });
            assert!(drawn.ports.iter().all(|port| port.placed.is_none() || port.caption != "_"), "no terminal `_`");
            let (ctx, mut canvas) = canvas_of(&drawn);
            let to = bare_edge(&drawn, arm);
            let intents = drag_with(&ctx, &mut canvas, (port_of(&drawn, "constant", false), to), 1.0, &Shown::default());
            // Unfolded, the placement chooses its height.
            let y = tabs.then(|| height_on_the_grid(&drawn, "@4", to.y));
            let expected = Intent::AddYield { structure: "@4".to_owned(), arm: arm.to_owned(), value: "constant".to_owned(), y };
            assert_eq!(intents, vec![expected], "tabs {tabs}, arm {arm}");
        }
    }
}

/// Ctrl and a drag that moves the end of a wire inside an arm keeps its value: on the edge of the arm it adds no output and
/// says why, and the wire stays as it was (notation 2.6, the row "Ctrl+drag"). A new wire from the same value adds it.
#[test]
fn a_wire_moved_by_ctrl_does_not_add_an_output_to_a_structure_that_gives_nothing() {
    let text = "labcraft 1\n\nuse core\n\nfn main(c: bool, v: f64) -> (y: f64) {\n    _ = match c {\n        true => {\n            a = core.abs(v)\n            b = core.abs(a)\n        }\n        false => {\n        }\n    }\n    y = v\n}\n";
    let drawn = drawing(text, &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    let none = Shown::default();
    let edge = bare_edge(&drawn, "true");
    let wired = drawn.ports.iter().find(|port| port.input && !port.frame && port.value == "a").expect("the input of `b`");
    let intents = drag_holding(&ctx, &mut canvas, (wiring::centre(wired), edge), 0.2, egui::Modifiers::COMMAND, &none);
    assert_eq!(intents, vec![Intent::Say(says!("Ctrl and a drag does not add an output to a structure: draw a new wire from the value"))]);
    let intents = drag_with(&ctx, &mut canvas, (port_of(&drawn, "a", false), edge), 1.0, &none);
    assert_eq!(intents, vec![Intent::AddYield { structure: "@6".to_owned(), arm: "true".to_owned(), value: "a".to_owned(), y: None }]);
}

/// #379: a structure whose arms yield to `_` gives something, which `_` discards (spec 6.1): it keeps its terminals `_`, which
/// take no wire, on the arm or on the structure.
#[test]
fn the_underscore_of_a_structure_that_yields_takes_no_wire() {
    let yielding = "labcraft 1

fn main(c: bool, v: f64) -> (y: f64) {
    _ = match c {
        true => yield 1.0
        false => yield ?
    }
    y = v
}
";
    let drawn = drawing(yielding, &ViewState::default());
    let from = drawn.ports.iter().position(|port| port.frame && !port.input && port.name == "v").expect("the input `v`");
    let verdicts = labcraft_diagram::wiring(&drawn, from);
    let unnamed: Vec<usize> = (0..drawn.ports.len()).filter(|&at| drawn.ports[at].caption == "_").collect();
    assert_eq!(unnamed.len(), 3, "its output and the `yield` of each arm");
    assert!(unnamed.iter().all(|&at| verdicts.get(at) == Some(&None)), "{verdicts:?}");
}

/// Three error chains joined, the last place a hole (notation 2.6, #419).
const MERGE: &str = "labcraft 1\n\nuse errors\n\nfn main(e1: error, e2: error) -> (err: error) {\n    err = errors.merge(e1, e2, ?)\n}\n";

/// The middle of the bottom edge of the node `name`, in units.
fn bottom_of(drawing: &Drawing, name: &str) -> Pos2 {
    let placed = drawing.placed.iter().find(|placed| placed.name == name).unwrap();
    Pos2::new((placed.x + placed.width / 2) as f32 / 100.0, (placed.y + placed.height) as f32 / 100.0)
}

#[test]
fn the_bottom_edge_of_a_variadic_call_adds_holes_down_and_removes_values_up() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(MERGE, &ViewState::default());
    let placed = drawn.placed.iter().find(|placed| placed.name == "err").unwrap();
    assert_eq!(placed.values, "err.errs");
    // Three values, 8 + 16 + 8 high (notation 3.2).
    assert_eq!(placed.height, 3200);
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let edge = bottom_of(&drawn, "err");
    // Down 17: two places of 8, two holes.
    let intents = drag_with(&ctx, &mut canvas, (edge, edge + Vec2::new(0.0, 17.0)), 1.0, &none);
    let added = Intent::Values { to: "err.errs".to_owned(), add: 2, remove: Vec::new(), label: "Add 2 holes".to_owned() };
    assert_eq!(intents, vec![added]);
    canvas.cancel_move();
    // Up two places: the hole, then `e2` with its wire, the last first.
    let intents = drag_with(&ctx, &mut canvas, (edge, edge - Vec2::new(0.0, 16.0)), 2.0, &none);
    let removed = Intent::Values {
        to: "err.errs".to_owned(),
        add: 0,
        remove: vec!["err.errs.2".to_owned(), "err.errs.1".to_owned()],
        label: "Remove a hole and `e2` with its wire".to_owned(),
    };
    assert_eq!(intents, vec![removed]);
    canvas.cancel_move();
    // Back where it started: nothing.
    let intents = drag_with(&ctx, &mut canvas, (edge, edge + Vec2::new(3.0, 3.0)), 3.0, &none);
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Values { .. } | Intent::Move { .. })), "{intents:?}");
}

#[test]
fn escape_puts_the_bottom_edge_back() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(MERGE, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let edge = bottom_of(&drawn, "err");
    let button =
        |at, pressed| egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
    let far = edge + Vec2::new(0.0, 24.0);
    let mut intents = Vec::new();
    for (at, events) in [
        vec![egui::Event::PointerMoved(edge), button(edge, true)],
        vec![egui::Event::PointerMoved(edge + Vec2::new(0.0, 12.0))],
        vec![egui::Event::PointerMoved(far), key(egui::Key::Escape, egui::Modifiers::NONE)],
        vec![egui::Event::PointerMoved(far), button(far, false)],
    ]
    .into_iter()
    .enumerate()
    {
        intents.extend(frame_shown(&ctx, &mut canvas, 0.2 + at as f64 * 0.1, events, &none).2);
    }
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Values { .. } | Intent::Move { .. })), "{intents:?}");
}

#[test]
fn the_bottom_edge_of_another_call_moves_it() {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    let drawn = drawing(ROW, &ViewState::default());
    assert!(drawn.placed.iter().all(|placed| placed.values.is_empty()));
    canvas.set_drawing(drawn.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let none = Shown::default();
    frame_shown(&ctx, &mut canvas, 0.0, Vec::new(), &none);
    let edge = bottom_of(&drawn, "b") - Vec2::new(0.0, 1.0);
    let intents = drag_with(&ctx, &mut canvas, (edge, edge + Vec2::new(0.0, 16.0)), 1.0, &none);
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Values { .. })), "{intents:?}");
    assert!(intents.iter().any(|intent| matches!(intent, Intent::Move { .. })), "{intents:?}");
}

#[test]
fn delete_on_a_value_in_focus_removes_it() {
    let mut canvas = Canvas::new();
    let drawn = drawing(MERGE, &ViewState::default());
    canvas.set_drawing(drawn.clone(), false);
    let at = |name: &str| drawn.ports.iter().position(|port| port.input && port.name == name);
    canvas.port_focus = at("err.errs.1");
    assert_eq!(canvas.value_in_focus(), Some(("err.errs.1".to_owned(), "Remove `e2` with its wire".to_owned())));
    canvas.port_focus = at("err.errs.2");
    assert_eq!(canvas.value_in_focus(), Some(("err.errs.2".to_owned(), "Remove a hole".to_owned())));
    // An input of another node keeps the meaning of Delete of today.
    let row = drawing(ROW, &ViewState::default());
    canvas.set_drawing(row.clone(), false);
    canvas.port_focus = row.ports.iter().position(|port| port.input && !port.name.is_empty());
    assert_eq!(canvas.value_in_focus(), None);
}

// Naming an element (notation 2.6, #525): the list of the elements opens on the input of an element parameter, its tag
// or its hole, and on a `ui.get` or a `ui.set`; a choice is `input.set_element`.

const NAMES_MAIN: &str = "labcraft 1\n\nuse ui\n\nfn main(go: element bool) -> (reads: i32) {\n    reads = wait_for(stop: halt)\n    put = ui.set(count, reads)\n}\n\npanel {\n    control halt: button\n    indicator lamp: led\n    indicator count: numeric\n}\n";
const NAMES_CALLEE: &str =
    "labcraft 1\n\nuse ui\n\nfn wait_for(stop: element bool, n: i32 = 1) -> (reads: i32) {\n    pressed = ui.get(stop)\n    reads = n\n}\n";

/// Worked out by hand from spec 10.1: the list of `reads.stop` opens on `halt`, which it names; the arrows skip `count`,
/// an `i32`, greyed; Down then Enter names `lamp`, the next that fits. Escape closes it and names nothing.
#[test]
fn a_double_click_on_a_tag_opens_the_list_of_the_elements_and_a_choice_names_one() {
    let drawn = drawing_of(&[("main.lcf", NAMES_MAIN), ("wait_for.lcf", NAMES_CALLEE)], &ViewState::default());
    let call = drawn.placed.iter().position(|node| node.name == "reads").expect("the call");
    let tag = drawn.ports.iter().filter(|port| port.placed == Some(call)).find_map(|port| port.tag).map(fields::units).expect("the tag");
    let (ctx, mut canvas) = canvas_of(&drawn);
    let intents = double_click(&ctx, &mut canvas, tag.center(), 0.2);
    assert!(!intents.iter().any(|intent| matches!(intent, Intent::Open { .. })), "{intents:?}");
    assert_eq!(canvas.naming.as_ref().map(|naming| naming.to.as_str()), Some("reads.stop"));
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.8, vec![key(egui::Key::ArrowDown, egui::Modifiers::NONE)], &Shown::default());
    assert!(intents.is_empty(), "{intents:?}");
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.9, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &Shown::default());
    assert_eq!(intents, [Intent::SetElement { to: "reads.stop".to_owned(), element: Some("lamp".to_owned()) }]);
    assert!(canvas.naming.is_none());
    // Escape closes it, naming nothing.
    double_click(&ctx, &mut canvas, tag.center(), 1.2);
    assert!(canvas.naming.is_some());
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 1.8, vec![key(egui::Key::Escape, egui::Modifiers::NONE)], &Shown::default());
    assert!(intents.is_empty() && canvas.naming.is_none(), "{intents:?}");
}

/// A `ui.set` opens the list on its face and on the name of its element, under it; the terminal of the element parameter in focus opens it with Enter, and gives
/// Delete what it clears (#525).
#[test]
fn a_ui_node_and_a_terminal_in_focus_open_the_list_too() {
    let drawn = drawing_of(&[("main.lcf", NAMES_MAIN), ("wait_for.lcf", NAMES_CALLEE)], &ViewState::default());
    let (ctx, mut canvas) = canvas_of(&drawn);
    double_click(&ctx, &mut canvas, centre_of(&drawn, "put"), 0.2);
    assert_eq!(canvas.naming.as_ref().map(|naming| naming.to.as_str()), Some("put.element"));
    frame_shown(&ctx, &mut canvas, 0.8, vec![key(egui::Key::Escape, egui::Modifiers::NONE)], &Shown::default());
    // On the name of its element, under its block, too.
    assert!(canvas.naming.is_none());
    let name = drawn.placed.iter().find(|node| node.name == "put").and_then(|node| node.element_box).expect("the name");
    let name = crate::fields::units(name).center();
    double_click(&ctx, &mut canvas, name, 1.6);
    assert_eq!(canvas.naming.as_ref().map(|naming| naming.to.as_str()), Some("put.element"));
    frame_shown(&ctx, &mut canvas, 2.4, vec![key(egui::Key::Escape, egui::Modifiers::NONE)], &Shown::default());
    // Not where the name is not drawn, nor where it lies over the block of another node, which takes the double-click.
    let found = |drawing: &Drawing, reach: Option<f32>| crate::naming::input_at(drawing, name, reach, &|_| egui::Vec2::ZERO, &|_| true);
    assert!(found(&drawn, Some(6.0)).is_some() && found(&drawn, None).is_none());
    let mut over = (*drawn).clone();
    let other = over.placed.iter_mut().find(|node| node.name == "reads").expect("the call");
    (other.x, other.y) = ((name.x * 100.0) as i64 - 500, (name.y * 100.0) as i64 - 500);
    assert_eq!(found(&over, Some(6.0)), None);
    let stop = drawn.ports.iter().position(|port| port.name == "reads.stop").expect("the terminal");
    canvas.port_focus = Some(stop);
    assert_eq!(canvas.element_in_focus().as_deref(), Some("reads.stop"));
    frame_shown(&ctx, &mut canvas, 2.6, vec![key(egui::Key::Enter, egui::Modifiers::NONE)], &Shown::default());
    assert_eq!(canvas.naming.as_ref().map(|naming| naming.to.as_str()), Some("reads.stop"));
}

/// An element of the view `Panel` dragged to `unit` (#575): what that frame paints, and what the release there asks for.
fn element_dropped(drawn: &Arc<Drawing>, element: &str, unit: Pos2, shown: &Shown) -> (Vec<ClippedShape>, Vec<Intent>) {
    let (ctx, mut canvas) = canvas_of(drawn);
    let at = canvas.rect.min + unit.to_vec2();
    let dragged = labcraft_diagram::DraggedElement { function: "main".to_owned(), element: element.to_owned() };
    egui::DragAndDrop::set_payload(&ctx, dragged);
    let (painted, _, intents) = frame_shown(&ctx, &mut canvas, 0.2, vec![egui::Event::PointerMoved(at)], shown);
    assert!(intents.is_empty(), "{intents:?}");
    let release = egui::Event::PointerButton { pos: at, button: PointerButton::Primary, pressed: false, modifiers: egui::Modifiers::NONE };
    let (_, _, intents) = frame_shown(&ctx, &mut canvas, 0.3, vec![release], shown);
    assert!(!egui::DragAndDrop::has_any_payload(&ctx));
    (painted, intents)
}

/// The rings painted in `token`, each its centre and the width of its line, without the one of the terminal under the pointer.
fn rings(painted: &[ClippedShape], token: &str) -> Vec<(Pos2, f32)> {
    let ink = Theme::Light.color(token);
    let ring = |shape: &Painted| match shape {
        Painted::Circle(circle) if circle.fill == Color32::TRANSPARENT && circle.stroke.color == ink && circle.stroke.width != 1.5 => {
            Some((circle.center, circle.stroke.width))
        }
        _ => None,
    };
    leaves(painted).iter().filter_map(ring).collect()
}

/// Notation 2.6, by hand from spec 10.1: `reads.stop` takes an `element bool`, so `lamp`, a `led`, on its terminal or on its
/// tag; `count`, an `i32`, is refused there with the reason, and a `ui.set` takes every element. Beside them, nothing.
#[test]
fn an_element_dropped_on_an_input_that_takes_it_is_named_there() {
    let drawn = drawing_of(&[("main.lcf", NAMES_MAIN), ("wait_for.lcf", NAMES_CALLEE)], &ViewState::default());
    let shown = Shown::default();
    let named = |to: &str, element: &str| [Intent::SetElement { to: to.to_owned(), element: Some(element.to_owned()) }];
    let port = drawn.ports.iter().find(|port| port.name == "reads.stop").expect("the terminal");
    let stop = wiring::centre(port);
    let call = drawn.placed.iter().position(|node| node.name == "reads").expect("the call");
    let tag = drawn.ports.iter().filter(|port| port.placed == Some(call)).find_map(|port| port.tag).map(fields::units).expect("the tag");

    let (painted, intents) = element_dropped(&drawn, "lamp", stop, &shown);
    assert_eq!(intents, named("reads.stop", "lamp"));
    assert!(matches!(rings(&painted, "select.stroke")[..], [(_, 2.0)]), "{:?}", rings(&painted, "select.stroke"));
    assert_eq!(element_dropped(&drawn, "lamp", tag.center(), &shown).1, named("reads.stop", "lamp"));

    let (painted, intents) = element_dropped(&drawn, "count", stop, &shown);
    assert!(intents.is_empty(), "{intents:?}");
    assert!(matches!(rings(&painted, "mark.invalid")[..], [(_, 2.0)]), "{:?}", rings(&painted, "mark.invalid"));
    assert!(texts(&painted).iter().any(|text| text == "count is not of the type of this parameter"), "{:?}", texts(&painted));

    let (painted, intents) = element_dropped(&drawn, "halt", centre_of(&drawn, "put"), &shown);
    assert_eq!(intents, named("put.element", "halt"));
    // The terminal that takes it too is marked, thinner.
    assert!(matches!(rings(&painted, "select.stroke")[..], [(_, 1.0)]), "{:?}", rings(&painted, "select.stroke"));

    let (_, intents) = element_dropped(&drawn, "lamp", centre_of(&drawn, "reads"), &shown);
    assert!(intents.is_empty(), "{intents:?}");
    let read_only = Shown { read_only: Some(says!("read only")), ..Shown::default() };
    let (painted, intents) = element_dropped(&drawn, "lamp", stop, &read_only);
    assert!(intents.is_empty(), "{intents:?}");
    assert!(rings(&painted, "select.stroke").is_empty());
}
