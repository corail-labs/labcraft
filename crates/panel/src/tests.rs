//! The display lists and the values, with no window. Every expected value is worked out by hand from the documents.

use labcraft_types::panel::{Rect, Size};
use serde_json::{Value, json};

use crate::list::{Align, Shape};
use crate::{Element, Look, display_list, size, value};

fn element(kind: &str, control: bool, value: Option<Value>) -> Element {
    let (width, height) = labcraft_types::panel::kind(kind).map_or((144, 48), |kind| (kind.size.width, kind.size.height));
    Element {
        name: "x".to_owned(),
        kind: kind.to_owned(),
        control,
        arguments: Vec::new(),
        place: Rect { x: 0, y: 0, size: Size { width, height } },
        value,
    }
}

fn texts(shapes: &[Shape]) -> Vec<&str> {
    shapes.iter().filter_map(|shape| if let Shape::Text { text, .. } = shape { Some(text.as_str()) } else { None }).collect()
}

fn fills(shapes: &[Shape]) -> Vec<&str> {
    shapes
        .iter()
        .filter_map(|shape| match shape {
            Shape::Rect { fill, .. } | Shape::Circle { fill, .. } => *fill,
            _ => None,
        })
        .collect()
}

/// Every token that a widget names is one of the theme (notation 8): none is drawn magenta.
#[test]
fn every_token_of_every_widget_is_of_the_theme() {
    let looks = [Look::default(), Look { focused: true, held: true, typed: Some("1") }];
    let values = [
        None,
        Some(json!(true)),
        Some(json!("230.03 V")),
        Some(json!("Verdict.Pass")),
        Some(json!([1, 2, [[3, 4], [5, 6], [7], [8], [9], [10], [11]]])),
        Some(json!({ "t": [0, 1], "a": [1, 2], "b": [2, 3] })),
    ];
    for kind in ["numeric", "text_box", "button", "switch", "led", "chart", "graph", "dial"] {
        for control in [true, false] {
            for value in &values {
                for look in looks {
                    for shape in display_list(&element(kind, control, value.clone()), look) {
                        let tokens = match &shape {
                            Shape::Rect { fill, stroke, .. } | Shape::Circle { fill, stroke, .. } => [*fill, stroke.map(|stroke| stroke.token)],
                            Shape::Line { stroke, .. } | Shape::Polyline { stroke, .. } => [Some(stroke.token), None],
                            Shape::Text { token, .. } => [Some(*token), None],
                        };
                        for token in tokens.into_iter().flatten() {
                            assert!(labcraft_diagram::style::color(token, false).is_some(), "{kind}: {token}");
                        }
                    }
                }
            }
        }
    }
}

/// The label is the name, or `label:` (spec 10); a `numeric` shows its value at the end of its field, as JSON writes it.
#[test]
fn a_numeric_shows_its_label_and_its_value() {
    let mut numeric = element("numeric", false, Some(json!("230.03 V")));
    assert_eq!(texts(&display_list(&numeric, Look::default())), ["x", "230.03 V"]);
    numeric.arguments.push(("label".to_owned(), "Voltage".to_owned()));
    let shapes = display_list(&numeric, Look::default());
    assert_eq!(texts(&shapes), ["Voltage", "230.03 V"]);
    assert!(shapes.iter().any(|shape| matches!(shape, Shape::Text { align: Align::End, text, .. } if text == "230.03 V")));
    // An indicator has the fill of a readout, and no outline; a control the fill of a field, its outline, and its arrows.
    assert_eq!(fills(&shapes), ["panel.readout"]);
    assert!(shapes.iter().all(|shape| !matches!(shape, Shape::Polyline { .. })));
    let control = Element { control: true, ..numeric };
    let shapes = display_list(&control, Look::default());
    assert_eq!(fills(&shapes), ["panel.field"]);
    assert_eq!(shapes.iter().filter(|shape| matches!(shape, Shape::Polyline { .. })).count(), 2);
}

/// What is typed is shown in place of the value, from the start of the field, with a caret; the focus is a ring.
#[test]
fn a_value_typed_is_shown_with_a_caret() {
    let text_box = element("text_box", true, Some(json!("MEAS?")));
    let shapes = display_list(&text_box, Look { focused: true, held: false, typed: Some("*IDN") });
    assert!(shapes.iter().any(|shape| matches!(shape, Shape::Text { text, caret: true, align: Align::Start, .. } if text == "*IDN")));
    assert!(shapes.iter().any(|shape| matches!(shape, Shape::Rect { stroke: Some(stroke), .. } if stroke.token == "select.stroke")));
}

/// A `button` pressed, held by the user or true for the run, is in the colour of what is on, its label on it.
#[test]
fn a_button_pressed_is_lit() {
    let button = element("button", true, Some(json!(false)));
    assert_eq!(fills(&display_list(&button, Look::default())), ["panel.button"]);
    assert_eq!(fills(&display_list(&button, Look { held: true, ..Look::default() })), ["panel.accent"]);
    let pressed = element("button", true, Some(json!(true)));
    let shapes = display_list(&pressed, Look::default());
    assert_eq!(fills(&shapes), ["panel.accent"]);
    assert!(shapes.iter().any(|shape| matches!(shape, Shape::Text { token: "panel.accent.text", align: Align::Middle, .. })));
}

/// A `switch` on has its track lit and its knob at the end: 36 wide, radius 10, so its center at 26.
#[test]
fn a_switch_on_has_its_knob_at_the_end() {
    let knob = |on: bool| {
        display_list(&element("switch", true, Some(json!(on))), Look::default())
            .into_iter()
            .find_map(|shape| if let Shape::Circle { center, .. } = shape { Some(center.x) } else { None })
    };
    assert_eq!(knob(false), Some(10.0));
    assert_eq!(knob(true), Some(26.0));
    assert_eq!(fills(&display_list(&element("switch", true, Some(json!(true))), Look::default())), ["panel.accent", "panel.accent.text"]);
}

/// A `led` is grey when off and lit when on, neither green nor red; on an enumeration, lit with the name of its variant
/// (notation 3.1).
#[test]
fn a_led_is_lit_with_its_variant() {
    let led = |value: Option<Value>| display_list(&element("led", false, value), Look::default());
    assert_eq!(fills(&led(None)), ["panel.off"]);
    assert_eq!(fills(&led(Some(json!(false)))), ["panel.off"]);
    assert_eq!(fills(&led(Some(json!(true)))), ["panel.accent"]);
    let shapes = led(Some(json!("Verdict.Fail")));
    assert_eq!(fills(&shapes), ["panel.accent"]);
    assert_eq!(texts(&shapes), ["x", "Fail"]);
    assert_eq!(texts(&led(Some(json!({ "Reading.Value": ["230.0 V"] })))), ["x", "Value"]);
}

/// A kind that the table does not hold is a plain box with its name and its value (spec 10).
#[test]
fn another_kind_is_a_plain_box() {
    let shapes = display_list(&element("dial", false, Some(json!(3))), Look::default());
    assert_eq!(texts(&shapes), ["x", "3"]);
    assert_eq!(fills(&shapes), ["panel.readout"]);
}

/// The panel holds (0, 0) and every element, with 16 around (spec 11.5): one at (0, 0) of 144 by 48 gives 176 by 80;
/// one more at (-8, 100) of 64 by 48 gives from -8 to 144 by 0 to 148, so 184 by 180, with (0, 0) at (24, 16).
#[test]
fn a_panel_has_the_size_of_its_elements() {
    let first = element("numeric", true, None);
    let (one, zero) = size(std::slice::from_ref(&first));
    assert_eq!((one.x, one.y, zero.x, zero.y), (176.0, 80.0, 16.0, 16.0));
    let second = Element { place: Rect { x: -8, y: 100, size: Size { width: 64, height: 48 } }, ..element("led", false, None) };
    let (two, zero) = size(&[first, second]);
    assert_eq!((two.x, two.y, zero.x, zero.y), (184.0, 180.0, 24.0, 16.0));
    let (empty, _) = size(&[]);
    assert_eq!((empty.x, empty.y), (32.0, 32.0));
}

#[test]
fn the_text_of_a_value_is_as_json_writes_it() {
    assert_eq!(value::text(&json!(12)), "12");
    assert_eq!(value::text(&json!(12.0)), "12.0");
    assert_eq!(value::text(&json!("230.03 V")), "230.03 V");
    assert_eq!(value::text(&json!(true)), "true");
    // As spec 5.4 writes a complex number, and the runtime too: its unit once, at the end.
    assert_eq!(value::text(&json!({ "re": "1.0 V", "im": "-0.5 V" })), "1.0 - 0.5i V");
    assert_eq!(value::text(&json!({ "re": 1.0, "im": 2.0 })), "1.0 + 2.0i");
    assert_eq!(value::text(&json!({ "$len": 4000, "$head": "abc" })), "abc…");
    assert_eq!(value::text(&json!([1, 2])), "[1,2]");
}

/// By the last digit shown (ide.md 3): `12` and `13`, `0.25` and `0.26`, `"230.03 V"` and `"230.02 V"`, `"-0.1 s"` and
/// `"0.0 s"`, `"9 V"` and `"10 V"`; none for an exponent or a complex number.
#[test]
fn a_numeric_steps_by_its_last_digit_shown() {
    assert_eq!(value::step(&json!(12), true), Some(json!(13)));
    assert_eq!(value::step(&json!(12), false), Some(json!(11)));
    assert_eq!(value::step(&json!(0.25), true), Some(json!(0.26)));
    assert_eq!(value::step(&json!(12.0), true), Some(json!(12.1)));
    assert_eq!(value::step(&json!("230.03 V"), false), Some(json!("230.02 V")));
    assert_eq!(value::step(&json!("-0.1 s"), true), Some(json!("0.0 s")));
    assert_eq!(value::step(&json!("9 V"), true), Some(json!("10 V")));
    // In decimal, exactly, whatever the digits: 2^53 + 1 as JSON writes it, a float of 17 significant digits.
    assert_eq!(value::step(&json!("9007199254740993"), true), Some(json!("9007199254740994")));
    assert_eq!(value::step(&json!("230.07121730000001 V"), true), Some(json!("230.07121730000002 V")));
    assert_eq!(value::step(&json!("-0.01 V"), false), Some(json!("-0.02 V")));
    // A float whose last digit is below the gap between two floats takes the next one, never the same or a lower one.
    let x = 0.30000000000000004_f64;
    assert_eq!(value::step(&json!(x), true), Some(json!(x.next_up())));
    assert_eq!(value::step(&json!(18_446_744_073_709_551_614_u64), true), Some(json!(18_446_744_073_709_551_615_u64)));
    assert_eq!(value::step(&json!("1e16"), true), None);
    assert_eq!(value::step(&json!(1e16), true), None);
    assert_eq!(value::step(&json!({ "re": 1.0, "im": 0.0 }), true), None);
    assert_eq!(value::step(&json!("nan"), true), None);
}

#[test]
fn a_number_typed_is_sent_as_a_number_and_a_literal_as_text() {
    assert_eq!(value::typed_number(" 12 "), json!(12));
    assert_eq!(value::typed_number("0.5"), json!(0.5));
    assert_eq!(value::typed_number("230 V"), json!("230 V"));
    assert_eq!(value::typed_number("inf"), json!("inf"));
}
