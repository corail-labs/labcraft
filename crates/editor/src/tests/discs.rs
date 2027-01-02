//! The disc of an error on the canvas (diagram-editing.md 2.5; #1360): seen at the smallest zoom, and on a node just added once the user
//! leaves it. What is expected is read from the issue.

use super::*;

/// Two nodes with an empty input, `a` and `b`, and one without.
const EMPTY: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.add(x)\n    b = core.mul(x)\n    y = core.neg(x)\n}\n";

pub(super) fn marked(text: &str, view: &ViewState) -> Arc<Drawing> {
    let (checked, names) = checked_of(&[("main.lcf", text)]);
    let Drawn::Drawing(mut drawing) = draw(&checked, 0, &names, view, &DiagramLimits::default()) else { panic!("not drawn") };
    labcraft_diagram::mark(&mut drawing, checked.report.diagnostics());
    Arc::new(drawing)
}

fn canvas_on(drawn: Arc<Drawing>, zoom: f32) -> (egui::Context, Canvas) {
    let ctx = context();
    install_fonts(&ctx);
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawn, false);
    canvas.set_viewport(zoom, Vec2::ZERO);
    (ctx, canvas)
}

/// The boxes of the discs painted: of what is in `mark.invalid`, in each mesh that has the ink of the `!` too.
fn discs(painted: &[ClippedShape]) -> Vec<Rect> {
    let (red, ink) = (Theme::Light.color("mark.invalid"), Theme::Light.color("badge.text"));
    let of = |shape: Painted| {
        let Painted::Mesh(mesh) = shape else { return None };
        let of = |colour| mesh.vertices.iter().filter(move |vertex| vertex.color == colour).map(|vertex| vertex.pos);
        (of(ink).next().is_some() && of(red).next().is_some()).then(|| Rect::from_points(&of(red).collect::<Vec<Pos2>>()))
    };
    leaves(painted).into_iter().filter_map(of).collect()
}

fn shown(ctx: &egui::Context, canvas: &mut Canvas, time: f64, selected: &[&str]) -> usize {
    let selection = Selection { nodes: selected.iter().map(|name| (*name).to_owned()).collect(), ..Selection::default() };
    let shown = Shown { selection, ..Shown::default() };
    discs(&frame_shown(ctx, canvas, time, Vec::new(), &shown).0).len()
}

#[test]
fn a_disc_is_seen_at_the_smallest_zoom() {
    let drawn = marked(EMPTY, &ViewState::default());
    for (zoom, across) in [(1.0, 14.0), (2.0, 28.0), (MIN_ZOOM, 10.0)] {
        let (ctx, mut canvas) = canvas_on(drawn.clone(), zoom);
        let found = discs(&frame_with(&ctx, &mut canvas, 0.0, Vec::new()).0);
        assert_eq!(found.len(), 2, "{zoom}");
        // The edge of a circle fades over a point.
        assert!(found.iter().all(|disc| (disc.width() - across).abs() <= 1.1 && (disc.height() - across).abs() <= 1.1), "{zoom}: {found:?}");
    }
}

#[test]
fn a_node_just_added_has_its_disc_once_the_user_leaves_it() {
    let before = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.add(x)\n    y = core.neg(x)\n}\n";
    // What the user does after `b` is added with `y` selected, and how many discs show: that of `a` alone while `b` waits.
    let cases: [(&str, &[&[&str]], usize); 5] = [
        ("nothing", &[&["y"]], 1),
        ("selects it", &[&["b"], &["b"]], 1),
        ("selects it, then nothing", &[&["b"], &[]], 2),
        ("selects another", &[&["a"]], 2),
        ("comes back to it", &[&["a"], &["b"]], 2),
    ];
    for (what, selections, expected) in cases {
        let (ctx, mut canvas) = canvas_on(marked(before, &ViewState::default()), 1.0);
        assert_eq!(shown(&ctx, &mut canvas, 0.0, &["y"]), 1, "{what}");
        canvas.node_added("b");
        assert_eq!(shown(&ctx, &mut canvas, 0.1, &["y"]), 1, "{what}, before its drawing comes");
        canvas.set_drawing(marked(EMPTY, &ViewState::default()), false);
        assert_eq!(shown(&ctx, &mut canvas, 0.2, &["y"]), 1, "{what}, as it comes");
        let last = selections.iter().enumerate().map(|(at, selected)| shown(&ctx, &mut canvas, 0.3 + at as f64 / 10.0, selected)).last();
        assert_eq!(last, Some(expected), "{what}");
    }
    // Another node added: the first one no longer waits. A name changed: the same node waits.
    let (ctx, mut canvas) = canvas_on(marked(EMPTY, &ViewState::default()), 1.0);
    canvas.node_added("a");
    assert_eq!(shown(&ctx, &mut canvas, 0.0, &[]), 1);
    canvas.node_added("b");
    canvas.nodes_renamed(&[("b".to_owned(), "c".to_owned())]);
    canvas.set_drawing(marked(&EMPTY.replace("    b =", "    c ="), &ViewState::default()), false);
    let (painted, ..) = frame_with(&ctx, &mut canvas, 0.1, Vec::new());
    let on_a = centre_of(canvas.drawing().unwrap(), "a");
    assert!(matches!(discs(&painted).as_slice(), [only] if only.center().distance(on_a) < 40.0), "{:?} {on_a:?}", discs(&painted));
}

/// The list of the arms of a selector has a disc on the line of the arm that holds an error, beside that of its title.
#[test]
fn the_list_of_the_arms_says_which_holds_an_error() {
    let arm = |rank: usize| match rank {
        2 => format!("        {rank} => {{\n            a = core.add(x)\n            yield a\n        }}\n"),
        _ => format!("        {rank} => yield x\n"),
    };
    let arms: String = (0..14).map(arm).collect();
    let text =
        format!("labcraft 1\n\nuse core\n\nfn main(x: f64, n: i32) -> (y: f64) {{\n    y = match n {{\n{arms}        _ => yield 1.0\n    }}\n}}\n");
    let drawn = marked(&text, &ViewState { tabs: true, ..ViewState::default() });
    let title = drawn.tabs.iter().find(|tab| tab.kind == TabKind::Name && drawn.arms[tab.arm].arm == 0).expect("a selector");
    let at = units_of((title.x + title.width / 2, title.y + title.height / 2));
    let (ctx, mut canvas) = canvas_on(drawn.clone(), 1.0);
    let before = discs(&frame_with(&ctx, &mut canvas, 0.0, Vec::new()).0).len();
    click(&ctx, &mut canvas, at, 0.1);
    frame_with(&ctx, &mut canvas, 0.4, Vec::new());
    let after = discs(&frame_with(&ctx, &mut canvas, 0.5, Vec::new()).0).len();
    assert_eq!((before, after), (1, 2), "that of the title, then that of the line too");
}
