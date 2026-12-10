//! The canvas in the tree of AccessKit (notation 2.6) while the view moves (#651).

use super::*;

const CHAIN: &str = "labcraft 1

use core

fn main(x: f64) -> (y: f64) {
    a = core.add(x, 1.0)
    b = core.mul(a, 2.0)
    y = b
}
";

/// The tree of AccessKit of one frame of `canvas`.
fn tree(ctx: &egui::Context, canvas: &mut Canvas, time: f64) -> egui::accesskit::TreeUpdate {
    let mut output = ctx.run_ui(input(time), |ui| {
        canvas.show(ui, Theme::Light, &Shown::default());
    });
    let update = output.platform_output.accesskit_update.take().expect("AccessKit is on");
    output.drop_without_applying_deltas();
    update
}

type Nodes = Vec<(egui::accesskit::NodeId, egui::accesskit::Node)>;

/// The elements of the canvas in `update`, and its list.
fn elements(update: &egui::accesskit::TreeUpdate) -> (Nodes, egui::accesskit::Node) {
    let options = update.nodes.iter().filter(|(_, node)| node.role() == egui::accesskit::Role::ListBoxOption).cloned().collect();
    let list = update.nodes.iter().find(|(_, node)| node.role() == egui::accesskit::Role::ListBox).map(|(_, node)| node.clone());
    (options, list.expect("the canvas is a list box"))
}

/// A pan or a zoom moves every element on the screen, but in the tree no element changes: they are in the units of
/// the drawing, under a container that carries the viewport as its transform, so the adapter of the platform compares
/// thousands of unchanged elements and announces nothing for them. The list keeps no transform, so a menu that hangs
/// under it stays in the points of the window. Where the element of a node lands is worked out by hand from notation
/// 7: a point `p` of the drawing shows at `corner + (p - origin) × zoom` of the canvas.
#[test]
fn a_pan_or_a_zoom_changes_the_list_of_the_canvas_not_its_elements() {
    let ctx = context();
    ctx.enable_accesskit();
    let drawing = drawing(CHAIN, &ViewState::default());
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let (before, _) = elements(&tree(&ctx, &mut canvas, 0.0));
    let (zoom, origin) = (0.5, Vec2::new(30.0, 20.0));
    canvas.set_viewport(zoom, origin);
    let update = tree(&ctx, &mut canvas, 1.0);
    let (after, list) = elements(&update);
    assert!(!after.is_empty());
    assert_eq!(before, after, "an element changed with the viewport");
    assert!(list.transform().is_none(), "the list moves what hangs under it");
    // Where the element of node `b` shows, through the list's transform.
    let at = drawing.placed.iter().position(|placed| placed.name == "b").expect("node b");
    let area = select::node_rect(&drawing, at).expect("the box of b");
    let corner = canvas.rect.min;
    let expected = (corner + (area.min.to_vec2() - origin) * zoom, corner + (area.max.to_vec2() - origin) * zoom);
    let (id, element) =
        after.iter().find(|(_, node)| node.label().is_some_and(|label| label.split(", ").next() == Some("b"))).expect("the element of b");
    let bounds = element.bounds().expect("its bounds");
    let container = update.nodes.iter().find(|(_, node)| node.children().contains(id)).map(|(_, node)| node).expect("its container");
    let transform = container.transform().expect("the container's transform").as_coeffs();
    let shown = |x: f64, y: f64| (transform[0] * x + transform[2] * y + transform[4], transform[1] * x + transform[3] * y + transform[5]);
    let (min, max) = (shown(bounds.x0, bounds.y0), shown(bounds.x1, bounds.y1));
    for (got, want) in [(min.0, expected.0.x), (min.1, expected.0.y), (max.0, expected.1.x), (max.1, expected.1.y)] {
        assert!((got - f64::from(want)).abs() < 1e-3, "{min:?} {max:?} against {expected:?}");
    }
    // The container itself, by hand from notation 7: the scale is the zoom and the shift `corner - origin × zoom`, and
    // its own bounds are in its space, the units of the drawing: what the canvas shows, from `origin` over
    // `size / zoom`. Bounds left in the points of the window would be scaled and shifted twice.
    let (zoom, origin, corner, size) = (f64::from(zoom), (f64::from(origin.x), f64::from(origin.y)), corner, canvas.rect.size());
    let want = [zoom, 0.0, 0.0, zoom, f64::from(corner.x) - origin.0 * zoom, f64::from(corner.y) - origin.1 * zoom];
    for (got, want) in transform.iter().zip(want) {
        assert!((got - want).abs() < 1e-3, "{transform:?} against {want:?}");
    }
    let seen = container.bounds().expect("the container's bounds");
    let want = (origin.0, origin.1, origin.0 + f64::from(size.x) / zoom, origin.1 + f64::from(size.y) / zoom);
    for (got, want) in [(seen.x0, want.0), (seen.y0, want.1), (seen.x1, want.2), (seen.y1, want.3)] {
        assert!((got - want).abs() < 1e-3, "{seen:?} against {want:?}");
    }
}
