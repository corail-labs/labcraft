//! The widgets of the panel in WASM (D-22; `docs/acceptance-0.6.0.md`, common conditions): each kind turns an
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
        text: None,
        unit: None,
        variants: Vec::new().into(),
        kinds: Vec::new().into(),
        ty: None,
        shows: false,
        heard: false,
        fixed: false,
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

/// A `chart` and a `graph` draw in WASM: a `chart` of 100,000 points keeps at most four per column of its 269 (spec 10,
/// architecture 13.4), and a `graph` names its curves. In WASM, with `--nocapture`, the time that a display list takes,
/// for 500 points (the default `history:`) and for 100,000 (the most), measured and never judged.
#[test]
fn the_plots_draw_in_wasm() {
    let element = |kind_name: &str, arguments: Vec<(String, String)>, value| Element {
        name: "x".to_owned(),
        kind: kind_name.to_owned(),
        control: false,
        arguments,
        place: Rect { x: 0, y: 0, size: kind(kind_name).unwrap().size },
        value: Some(value),
        text: None,
        unit: None,
        variants: Vec::new().into(),
        kinds: Vec::new().into(),
        ty: None,
        shows: false,
        heard: false,
        fixed: false,
    };
    let chart = |points: usize| {
        let history = (0..points).map(|i| json!(format!("{} V", 230.0 + (i as f64 / 50.0).sin()))).collect();
        element("chart", vec![("history".to_owned(), points.to_string())], serde_json::Value::Array(history))
    };
    let drawn =
        |shapes: &[Shape]| -> usize { shapes.iter().map(|shape| if let Shape::Polyline { points, .. } = shape { points.len() } else { 0 }).sum() };
    assert!(drawn(&display_list(&chart(100_000), Look::default())) <= 4 * 269);
    let graph = display_list(&element("graph", Vec::new(), json!({ "t": ["0.0 s", "1.0 s"], "v": ["1.0 V", "2.0 V"] })), Look::default());
    assert!(graph.iter().any(|shape| matches!(shape, Shape::Text { text, .. } if text == "v (V)")));
    #[cfg(target_arch = "wasm32")]
    for points in [500, 100_000] {
        let chart = chart(points);
        let times = if points > 1000 { 10 } else { 200 };
        let start = js_sys::Date::now();
        for _ in 0..times {
            std::hint::black_box(display_list(std::hint::black_box(&chart), Look::default()));
        }
        let each = (js_sys::Date::now() - start) / f64::from(times);
        wasm_bindgen_test::console_log!("a chart of {points} points: {each:.3} ms a display list");
    }
}

/// A `dropdown` and an `error` draw in WASM: the name of the variant, and the category and the message of the error.
#[test]
fn the_widgets_of_4c_draw_in_wasm() {
    let element = |kind_name: &str, value| Element {
        name: "x".to_owned(),
        kind: kind_name.to_owned(),
        control: true,
        arguments: Vec::new(),
        place: Rect { x: 0, y: 0, size: kind(kind_name).unwrap().size },
        value: Some(value),
        text: None,
        unit: None,
        variants: vec!["Mode.Off".to_owned(), "Mode.Fast".to_owned()].into(),
        kinds: Vec::new().into(),
        ty: None,
        shows: false,
        heard: false,
        fixed: false,
    };
    let texts = |shapes: Vec<Shape>| -> Vec<String> {
        shapes.into_iter().filter_map(|shape| if let Shape::Text { text, .. } = shape { Some(text) } else { None }).collect()
    };
    assert_eq!(texts(display_list(&element("dropdown", json!("Mode.Fast")), Look::default())), ["x", "Fast"]);
    let error = json!({ "category": "io.timeout", "code": 0, "message": "no answer", "origin": {}, "others": [] });
    assert_eq!(texts(display_list(&Element { control: false, ..element("error", error) }, Look::default())), ["x", "io.timeout", "no answer"]);
}
