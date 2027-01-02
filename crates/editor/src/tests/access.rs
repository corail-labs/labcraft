//! The canvas in the tree of AccessKit (notation 2.6) while the view moves (#651).

use super::*;
use labcraft_diagram::Shape;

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

const DEFAULTS: &str = "labcraft 1

use core

fn main(voltage: f64[V] = 12 V, limit: f64[V]) -> (y: f64[V]) {
    a = core.add(voltage, 1 V)
    y = core.add(a, limit)
}
";

/// The element of `update` whose name is `label`, and those under it, each by its id for a program.
fn under(update: &egui::accesskit::TreeUpdate, label: &str) -> Vec<(String, egui::accesskit::Node)> {
    let (_, element) = update
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some(label))
        .unwrap_or_else(|| panic!("no element {label:?}: {:?}", update.nodes.iter().filter_map(|(_, n)| n.label()).collect::<Vec<_>>()));
    let parts = element.children().iter().filter_map(|child| update.nodes.iter().find(|(id, _)| id == child));
    parts.map(|(_, node)| (node.author_id().unwrap_or_default().to_owned(), node.clone())).collect()
}

/// The box of the text `text` drawn in `drawing`, by hand from its shape: from its baseline, its size above and 0.3 of it
/// below, as wide as the drawing says.
fn written(drawing: &Drawing, text: &str) -> egui::accesskit::Rect {
    let mut found = drawing.groups.iter().flat_map(|group| &group.shapes).filter_map(|shape| match shape {
        Shape::Text { x, y, size, width, runs, .. } if runs.iter().map(|run| run.text.as_str()).collect::<String>() == text => {
            let (size, width) = (i64::from(*size), i64::from(*width));
            let unit = |hundredths: i64| f64::from(hundredths as f32 / 100.0);
            let below = f64::from(size as f32 / 100.0 * 0.3);
            Some(egui::accesskit::Rect { x0: unit(*x), y0: unit(*y - size), x1: unit(*x + width), y1: unit(*y) + below })
        }
        _ => None,
    });
    let rect = found.next().unwrap_or_else(|| panic!("{text:?} is not drawn"));
    assert!(found.next().is_none(), "{text:?} is drawn twice");
    rect
}

/// An input of the function with a default says it, and the name of each terminal of the frame and each box of a value
/// has a place under the element of its terminal (notation 2.6, #1530): a group with no name, which a screen reader
/// passes over, that a program finds by its id. A pan or a zoom changes none of them (#651).
#[test]
fn the_names_and_the_boxes_of_values_have_places_under_their_terminals() {
    let ctx = context();
    ctx.enable_accesskit();
    let drawing = drawing(DEFAULTS, &ViewState::default());
    let mut canvas = Canvas::new();
    canvas.set_drawing(drawing.clone(), false);
    canvas.set_viewport(1.0, Vec2::ZERO);
    let before = tree(&ctx, &mut canvas, 0.0);
    canvas.set_viewport(0.75, Vec2::new(-20.0, -10.0));
    let after = tree(&ctx, &mut canvas, 1.0);
    let of_the_function = |name: &str| drawing.ports.iter().find(|port| port.placed.is_none() && port.caption == name).and_then(|port| port.constant);
    // `limit` has no default: a `?` stands in its place, which a double-click fills.
    let (default, required) = (of_the_function("voltage"), of_the_function("limit"));
    let constant = drawing.ports.iter().find_map(|port| port.constant.filter(|_| port.placed.is_some()));
    let area = |(x, y, width, height): labcraft_diagram::Area| {
        let unit = |hundredths: i64| f64::from(hundredths as f32 / 100.0);
        egui::accesskit::Rect { x0: unit(x), y0: unit(y), x1: unit(x + width), y1: unit(y + height) }
    };
    let (default, required) = (area(default.expect("the box of the default")), area(required.expect("the box of the `?`")));
    let constant = area(constant.expect("the box of the constant"));
    let want: [(&str, Vec<(&str, egui::accesskit::Rect)>); 4] = [
        ("input voltage, f64[V], default 12 V", vec![("name", written(&drawing, "voltage")), ("value", default)]),
        ("input limit, f64[V]", vec![("name", written(&drawing, "limit")), ("value", required)]),
        ("output y, f64[V]", vec![("name", written(&drawing, "y"))]),
        ("input b of a, f64[V], constant 1 V", vec![("value", constant)]),
    ];
    for (label, want) in want {
        for update in [&before, &after] {
            let parts = under(update, label);
            let got: Vec<&str> = parts.iter().map(|(id, _)| id.as_str()).collect();
            assert_eq!(got, want.iter().map(|&(id, _)| id).collect::<Vec<_>>(), "under {label:?}");
            for ((id, node), (_, want)) in parts.iter().zip(&want) {
                assert_eq!((node.role(), node.label(), node.transform()), (egui::accesskit::Role::Group, None, None), "{id} of {label:?}");
                let got = node.bounds().expect("its bounds");
                for (got, want) in [(got.x0, want.x0), (got.y0, want.y0), (got.x1, want.x1), (got.y1, want.y1)] {
                    assert!((got - want).abs() < 1e-3, "{id} of {label:?}: {got} for {want}");
                }
            }
        }
    }
}

const MEASURE: &str = "labcraft 1

fn measure(x: f64) -> (y: f64) {
    y = x
}
";

const LIKE_ITS_NAME: &str = "labcraft 1

fn main(measure: fn(f64) -> (f64) = measure, a_name_that_is_very_long_so_that_the_drawing_cuts_it_short: f64) -> () {}
";

/// A default that reads like its parameter gets one place for the name and one for the box, and a name drawn cut has a
/// place too.
#[test]
fn a_default_like_its_name_and_a_cut_name_have_their_places() {
    let ctx = context();
    ctx.enable_accesskit();
    let mut canvas = Canvas::new();
    let files = [("main.lcf", LIKE_ITS_NAME), ("measure.lcf", MEASURE)];
    canvas.set_drawing(drawing_of(&files, &ViewState::default()), false);
    let update = tree(&ctx, &mut canvas, 0.0);
    let parts: Vec<Vec<String>> = update
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == egui::accesskit::Role::ListBoxOption)
        .map(|(_, node)| under(&update, node.label().expect("its name")).into_iter().map(|(id, _)| id).collect())
        .collect();
    assert_eq!(parts, [["name", "value"], ["name", "value"]]);
}
