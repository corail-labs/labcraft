//! The widgets of the panel in WASM (D-22; `docs/acceptance-0.6.0.md`, common conditions): each kind of 4a turns an
//! element into its display list, and a `numeric` steps by its last digit shown. The window and the snapshots are in
//! the tests of `crates/panel`.
#![allow(clippy::unwrap_used, clippy::panic)]

use labcraft_panel::list::Shape;
use labcraft_panel::{Element, Look, display_list, value};
use labcraft_types::panel::{Rect, kind};
use serde_json::json;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// A `numeric` indicator of 144 by 48 shows its label and its value; a `led` on is lit, a `switch` on has its knob at 26;
/// a `text_box` shows its text; a `button` pressed is lit.
#[test]
fn the_widgets_of_4a_draw_in_wasm() {
    let element = |kind_name: &str, control: bool, value| Element {
        name: "x".to_owned(),
        kind: kind_name.to_owned(),
        control,
        arguments: vec![("label".to_owned(), "Voltage".to_owned())],
        place: Rect { x: 0, y: 0, size: kind(kind_name).unwrap().size },
        value: Some(value),
    };
    let texts = |shapes: Vec<Shape>| -> Vec<String> {
        shapes.into_iter().filter_map(|shape| if let Shape::Text { text, .. } = shape { Some(text) } else { None }).collect()
    };
    assert_eq!(texts(display_list(&element("numeric", false, json!("230.03 V")), Look::default())), ["Voltage", "230.03 V"]);
    let led = display_list(&element("led", false, json!(true)), Look::default());
    assert!(led.iter().any(|shape| matches!(shape, Shape::Circle { fill: Some("panel.accent"), .. })));
    let switch = display_list(&element("switch", true, json!(true)), Look::default());
    assert!(switch.iter().any(|shape| matches!(shape, Shape::Circle { center, .. } if center.x == 26.0)));
    assert_eq!(texts(display_list(&element("text_box", true, json!("MEAS?")), Look::default())), ["Voltage", "MEAS?"]);
    let button = display_list(&element("button", true, json!(true)), Look::default());
    assert!(button.iter().any(|shape| matches!(shape, Shape::Rect { fill: Some("panel.accent"), .. })));
    assert_eq!(value::step(&json!("230.03 V"), true), Some(json!("230.04 V")));
}
