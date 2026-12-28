//! A call with a wire and a name at each terminal (ide.md 4, "The help"): what holds whatever the block is.

use super::*;

use crate::named::NamedCall;

const SECTIONS: [(&str, &str); 5] = [
    ("by default", ""),
    ("on the four sides", "terminals {\n    top 5\n    left 3\n    top 3 b\n    top 4 c\n    bottom 2 d\n    bottom 4 z\n}\n"),
    ("all of the inputs on top", "terminals {\n    top 6\n    left 3\n    top 2 a\n    top 3 b\n    top 4 c\n    top 5 d\n}\n"),
    ("a wide block", "terminals {\n    top 60\n    left 8\n    left 1 a\n    left 2 b\n    left 3 c\n    left 7 d\n}\n"),
    ("the outputs on the left", "terminals {\n    left 6\n    left 1 y\n    left 2 z\n}\n"),
];

fn call_drawn(sections: &str) -> Drawing {
    let text =
        format!("labcraft 1\n\nfn g(a: f64, b: string, c: [f64], d: error = none) -> (y: f64, z: error) {{\n    y = a\n    z = d\n}}\n\n{sections}");
    let mut names = Interner::new();
    let mut root = LibrarySource::new(String::new(), String::new(), Origin::Project);
    root.files.push(SourceFile { shown: "g.lcf".to_owned(), content: Content::Bytes(Cow::Owned(text.into_bytes())) });
    let checked = check(root, &Nothing, &mut names, &Limits::default());
    labcraft_diagram::call_drawing(&checked, 0, &names, "g", &ViewState::default(), &DiagramLimits::default()).expect("the call")
}

/// The segments of a wire, from its points.
fn segments(points: &[(i64, i64)]) -> Vec<((i64, i64), (i64, i64))> {
    points.windows(2).map(|pair| (pair[0], pair[1])).collect()
}

/// Whether two segments along the axes have a point in common.
fn meet((a, b): ((i64, i64), (i64, i64)), (c, d): ((i64, i64), (i64, i64))) -> bool {
    let over = |a: i64, b: i64, c: i64, d: i64| a.min(b) <= c.max(d) && c.min(d) <= a.max(b);
    over(a.0, b.0, c.0, d.0) && over(a.1, b.1, c.1, d.1)
}

/// Six terminals: six names in the width given, no two at one place, each at the end of a wire along the axes that ends on its
/// terminal; no two wires meet, in a panel as wide as the `Inspector` by default and in a narrow one.
#[test]
fn each_terminal_has_its_wire_and_its_name() {
    let ctx = context();
    run_frame(&ctx, &mut Canvas::new(), input(0.0), &Shown::default());
    for (what, sections) in SECTIONS {
        let drawing = call_drawn(sections);
        for width in [244.0, 170.0] {
            let named = NamedCall::new(&ctx, Theme::Light, &drawing, width).expect("laid out");
            let (names, wires) = named.parts();
            assert_eq!((names.len(), wires.len()), (6, 6), "{what}");
            for (at, (caption, name)) in names.iter().enumerate() {
                let room = Rect::from_min_size(Pos2::ZERO, named.size()).expand(0.5);
                assert!(room.contains_rect(*name), "{what}, {width}: {name:?} out of {room:?}");
                assert!(!names[at + 1..].iter().any(|(_, other)| other.shrink(1.0).intersects(name.shrink(1.0))), "{what}, {width}: {names:?}");
                // One end of its wire is on its own terminal; the name is beside the other, at its height.
                let ends = [wires[at][0], wires[at][wires[at].len() - 1]];
                let own = |point: (i64, i64)| {
                    drawing.ports.iter().any(|port| !port.order && !port.latent && (port.x, port.y) == point && port.caption == *caption)
                };
                let outer = if own(ends[0]) { ends[1] } else { ends[0] };
                assert!(own(ends[0]) || own(ends[1]), "{what}: the wire of `{caption}` ends at {ends:?}");
                let outer = named.place_of(outer);
                assert!(
                    (outer.y - name.center().y).abs() < 1.0 && (outer.x - outer.x.clamp(name.left(), name.right())).abs() < 6.0,
                    "{what}: {caption}"
                );
            }
            for (at, wire) in wires.iter().enumerate() {
                assert!(segments(wire).iter().all(|(a, b)| a.0 == b.0 || a.1 == b.1), "{what}: {wire:?}");
                for other in &wires[at + 1..] {
                    let crossed = segments(wire).iter().any(|a| segments(other).iter().any(|b| meet(*a, *b)));
                    assert!(!crossed, "{what}, {width}: {wire:?} and {other:?}");
                }
            }
        }
    }
}
