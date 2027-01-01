//! The display lists and the values, with no window. Every expected value is worked out by hand from the documents.

use std::sync::Arc;

use kit_i18n::Said;
use labcraft_types::panel::{Rect, Size};
use serde_json::{Value, json};

use crate::list::{Align, Shape};
use crate::{Element, Look, display_list, size, value, widgets};

fn element(kind: &str, control: bool, value: Option<Value>) -> Element {
    let (width, height) = labcraft_types::panel::kind(kind).map_or((144, 48), |kind| (kind.size.width, kind.size.height));
    Element {
        name: "x".to_owned(),
        kind: kind.to_owned(),
        control,
        arguments: Vec::new(),
        place: Rect { x: 0, y: 0, size: Size { width, height } },
        value,
        text: None,
        unit: None,
        variants: Arc::from([]),
        kinds: Arc::from([]),
        ty: None,
        shows: false,
        heard: false,
        fixed: false,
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
    let looks = [Look::default(), Look { focused: true, held: true, typing: true, open: true }];
    let values = [
        None,
        Some(json!(true)),
        Some(json!("230.03 V")),
        Some(json!("Verdict.Pass")),
        Some(json!([1, 2, [[3, 4], [5, 6], [7], [8], [9], [10], [11]]])),
        Some(json!({ "t": [0, 1], "a": [1, 2], "b": [2, 3] })),
        Some(json!(null)),
        Some(json!({ "category": "io.timeout", "code": 1, "message": "late", "others": [{ "category": "dmm.overload" }] })),
    ];
    let variants: Vec<String> = (0..12).map(|n| format!("Mode.M{n}")).collect();
    for kind in ["numeric", "text_box", "button", "switch", "led", "chart", "graph", "dropdown", "error", "dial"] {
        for control in [true, false] {
            for value in &values {
                for look in looks {
                    let element = Element { variants: variants.clone().into(), ..element(kind, control, value.clone()) };
                    let mut shapes = display_list(&element, look);
                    shapes.extend(widgets::variant_list(&element, 5, 4, false));
                    for shape in shapes {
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

/// A field being typed into leaves its text to the text field over it (architecture 13.4): its label, its box and the ring of
/// the focus stay; at rest, its value is there.
#[test]
fn a_field_typed_into_leaves_its_text_to_the_text_field() {
    let text_box = element("text_box", true, Some(json!("MEAS?")));
    assert_eq!(texts(&display_list(&text_box, Look { focused: true, ..Look::default() })), ["x", "MEAS?"]);
    let shapes = display_list(&text_box, Look { focused: true, typing: true, ..Look::default() });
    assert_eq!(texts(&shapes), ["x"]);
    assert_eq!(fills(&shapes), ["panel.field"]);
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

fn polylines(shapes: &[Shape]) -> Vec<Vec<f32>> {
    shapes
        .iter()
        .filter_map(|shape| if let Shape::Polyline { points, .. } = shape { Some(points.iter().map(|p| p.y).collect()) } else { None })
        .collect()
}

fn dropdown(control: bool, value: Option<Value>, variants: &[&str]) -> Element {
    Element { variants: variants.iter().map(|variant| (*variant).to_owned()).collect::<Vec<_>>().into(), ..element("dropdown", control, value) }
}

/// A `dropdown` shows the name of its variant (spec 10): a control in a field with a chevron at its end, down, up while its
/// list is open, its middle at 18 + 30 / 2 = 33; an indicator as a readout, without one.
#[test]
fn a_dropdown_shows_its_variant() {
    let control = dropdown(true, Some(json!("Mode.Fast")), &["Mode.Off", "Mode.Fast"]);
    let shapes = display_list(&control, Look::default());
    assert_eq!(texts(&shapes), ["x", "Fast"]);
    assert_eq!(fills(&shapes), ["panel.field"]);
    assert_eq!(polylines(&shapes), [[31.0, 35.0, 31.0]]);
    assert_eq!(polylines(&display_list(&control, Look { open: true, ..Look::default() })), [[35.0, 31.0, 35.0]]);
    let indicator = dropdown(false, Some(json!("Mode.Fast")), &[]);
    let shapes = display_list(&indicator, Look::default());
    assert_eq!(texts(&shapes), ["x", "Fast"]);
    assert_eq!(fills(&shapes), ["panel.readout"]);
    assert!(polylines(&shapes).is_empty());
    assert_eq!(texts(&display_list(&dropdown(true, None, &[]), Look::default())), ["x", ""]);
}

/// The list of a `dropdown` of 48 high is under it, from 50: 3 rows of 24 and 3 around, so 78 high, the one lit at
/// 50 + 3 + 2 * 24 = 101. Of 12 variants it shows 8 from the first asked, at most from the fifth, with a bar where they are:
/// on a track of 8 * 24 = 192 from 53, from 53 + 192 * 4 / 12 = 117 to 117 + 192 * 8 / 12 = 245.
#[test]
fn the_list_of_a_dropdown_shows_its_variants() {
    let three = dropdown(true, Some(json!("Mode.Fast")), &["Mode.Off", "Mode.Slow", "Mode.Fast"]);
    let shapes = widgets::variant_list(&three, 2, 0, false);
    assert_eq!(texts(&shapes), ["Off", "Slow", "Fast"]);
    assert_eq!(fills(&shapes), ["panel.field", "panel.accent"]);
    assert!(matches!(shapes.first(), Some(Shape::Rect { area, .. }) if (area.y, area.height) == (50.0, 78.0)));
    assert!(shapes.iter().any(|shape| matches!(shape, Shape::Rect { fill: Some("panel.accent"), area, .. } if area.y == 101.0)));
    assert!(shapes.iter().any(|shape| matches!(shape, Shape::Text { token: "panel.accent.text", text, .. } if text == "Fast")));
    assert!(shapes.iter().all(|shape| !matches!(shape, Shape::Line { .. })));

    let names: Vec<String> = (0..12).map(|n| format!("Mode.M{n}")).collect();
    let twelve = Element { variants: names.into(), ..three };
    let shapes = widgets::variant_list(&twelve, 5, 10, false);
    assert_eq!(texts(&shapes), ["M4", "M5", "M6", "M7", "M8", "M9", "M10", "M11"]);
    let bar = shapes.iter().find_map(|shape| if let Shape::Line { from, to, .. } = shape { Some((from.y, to.y)) } else { None });
    assert_eq!(bar, Some((117.0, 245.0)));
}

/// An `error` with nothing shows an empty readout; `none`, a grey mark and `none`; an error, a red mark, its category, its
/// code and `+1` for the error merged into it, its message under them; at its least size (30 high under its label), the
/// first line alone.
#[test]
fn an_error_shows_its_category_and_its_message() {
    let shapes = display_list(&element("error", false, None), Look::default());
    assert_eq!((texts(&shapes), fills(&shapes)), (vec!["x"], vec!["panel.readout"]));
    let shapes = display_list(&element("error", false, Some(json!(null))), Look::default());
    assert_eq!((texts(&shapes), fills(&shapes)), (vec!["x", "none"], vec!["panel.readout", "panel.off"]));
    let timeout = json!({
        "category": "io.timeout", "code": -1073807339, "message": "no answer", "origin": {},
        "others": [{ "category": "dmm.overload", "code": 0, "message": "", "origin": {}, "others": [] }]
    });
    let shapes = display_list(&element("error", false, Some(timeout.clone())), Look::default());
    assert_eq!(texts(&shapes), ["x", "io.timeout (-1073807339) +1", "no answer"]);
    assert_eq!(fills(&shapes), ["panel.readout", "panel.error"]);
    let least = Element { place: Rect { x: 0, y: 0, size: Size { width: 120, height: 48 } }, ..element("error", false, Some(timeout)) };
    assert_eq!(texts(&display_list(&least, Look::default())), ["x", "io.timeout (-1073807339) +1"]);
}

/// As spec 5.4 writes an error, its example: `io.timeout (-1073807339): no answer; dmm.overload`; a code of 0 and an empty
/// message are left out.
#[test]
fn an_error_is_spoken_as_string_format_writes_it() {
    let timeout = json!({
        "category": "io.timeout", "code": -1073807339, "message": "no answer", "origin": {},
        "others": [{ "category": "dmm.overload", "code": 0, "message": "", "origin": {}, "others": [] }]
    });
    assert_eq!(value::error_text(&timeout), "io.timeout (-1073807339): no answer; dmm.overload");
    assert_eq!(value::error_text(&json!(null)), "none");
    // A report keeps 32 merged errors and counts the others (commands.md 5): 1 kept and 67 left out make `+68`.
    let many = json!({
        "category": "io.timeout", "code": 0, "message": "", "origin": {},
        "others": [{ "category": "dmm.overload", "code": 0, "message": "", "origin": {}, "others": [] }], "others_more": 67
    });
    assert_eq!(value::error_text(&many), "io.timeout; dmm.overload; and 67 more");
    assert_eq!(value::error_lines(&many), ("io.timeout +68".to_owned(), None));
    // A code beyond 2^53 - 1 comes as a string; a message cut by a report as its head.
    let big = json!({ "category": "x.y", "code": "9007199254740993", "message": { "$len": 4000, "$head": "abc" }, "others": [] });
    assert_eq!(value::error_text(&big), "x.y (9007199254740993): abc…");
}

/// The variant chosen is the one written alike, or else the one of the same name.
#[test]
fn the_variant_chosen_is_found_by_its_name() {
    let variants = ["Mode.Off".to_owned(), "Mode.Fast".to_owned()];
    assert_eq!(value::chosen(&variants, Some(&json!("Mode.Fast"))), Some(1));
    assert_eq!(value::chosen(&variants, Some(&json!("lib.Mode.Fast"))), Some(1));
    assert_eq!(value::chosen(&variants, Some(&json!("Mode.Slow"))), None);
    assert_eq!(value::chosen(&variants, None), None);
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

/// A number typed alone into a `numeric` takes the unit it shows (ide.md 3, #610), which the element carries (`diagram`
/// works it out from its type and its `format:`); whatever its value and its text. Each expected value is the number typed,
/// a space and that unit; a number typed with a unit is sent as typed, and the run converts it (`500 mV` is 0.5 V) or
/// refuses it (`2 A`).
#[test]
fn a_number_typed_alone_takes_the_unit_the_numeric_shows() {
    let shown = |unit: Option<&str>, value: Option<Value>, text: Option<&str>| Element {
        unit: unit.map(str::to_owned),
        text: text.map(str::to_owned),
        ..element("numeric", true, value)
    };
    let volts = shown(Some("V"), Some(json!("5.0 V")), Some("5.00 V"));
    assert_eq!(value::typed_value(&volts, " 5 "), Ok(json!("5 V")));
    assert_eq!(value::typed_value(&volts, "0.5"), Ok(json!("0.5 V")));
    assert_eq!(value::typed_value(&volts, "500 mV"), Ok(json!("500 mV")));
    assert_eq!(value::typed_value(&volts, "2 A"), Ok(json!("2 A")));
    // The numbers that JSON writes as text take it too.
    assert_eq!(value::typed_value(&volts, "inf"), Ok(json!("inf V")));
    assert_eq!(value::typed_value(&volts, "-inf"), Ok(json!("-inf V")));
    assert_eq!(value::typed_value(&volts, "nan"), Ok(json!("nan V")));
    // In any case or spelling that reads as a number that is not finite, sent as typed with the unit.
    for typed in ["NaN", "Inf", "+inf", "infinity", "-Infinity"] {
        assert_eq!(value::typed_value(&volts, typed), Ok(json!(format!("{typed} V"))));
    }
    assert_eq!(value::typed_value(&volts, "infinite"), Ok(json!("infinite")));
    // The unit is the element's, not read off what it shows: an input with no default has no value yet; a text padded with a
    // fill, `*>14.2 mV`, or a value the operator typed in another unit, change nothing.
    assert_eq!(value::typed_value(&shown(Some("V"), None, None), "5"), Ok(json!("5 V")));
    assert_eq!(value::typed_value(&shown(Some("mV"), Some(json!("5.0 V")), Some("****5000.00 mV")), "5"), Ok(json!("5 mV")));
    assert_eq!(value::typed_value(&shown(Some("V"), Some(json!("2 A")), None), "5"), Ok(json!("5 V")));
    // An integer, `i32[mV]`: `7.5` is sent as 7.5 mV, which the run refuses as it refuses `7.5 mV` typed.
    assert_eq!(value::typed_value(&shown(Some("mV"), Some(json!("3 mV")), None), "7.5"), Ok(json!("7.5 mV")));
    // A `duration` shows seconds.
    assert_eq!(value::typed_value(&shown(Some("s"), Some(json!("0.1 s")), None), "5"), Ok(json!("5 s")));
    // No unit shown: the number alone, as before, whatever its value says.
    assert_eq!(value::typed_value(&shown(None, Some(json!(12.5)), Some("12.50")), "5"), Ok(json!(5)));
    assert_eq!(value::typed_value(&shown(None, Some(json!("230.0 V")), None), "5"), Ok(json!(5)));
    assert_eq!(value::typed_value(&shown(None, None, None), "inf"), Ok(json!("inf")));
    assert_eq!(value::typed_value(&shown(None, Some(json!(12.5)), None), "230 V"), Ok(json!("230 V")));
    // A number and a unit as typed into a control (ide.md 3): the space may go, and the case of the symbol, the prefix kept.
    assert_eq!(value::typed_value(&volts, "6V"), Ok(json!("6 V")));
    assert_eq!(value::typed_value(&volts, "6v"), Ok(json!("6 V")));
    assert_eq!(value::typed_value(&volts, "500mv"), Ok(json!("500 mV")));
    assert_eq!(value::typed_value(&volts, "2 MV"), Ok(json!("2 MV")));
    assert_eq!(value::typed_value(&shown(None, Some(json!(12.5)), None), "6 HZ"), Ok(json!("6 Hz")));
    // A unit that spells two is refused here, with both; a name that is no unit goes as typed, for the run to refuse.
    assert_eq!(value::typed_value(&volts, "2 pa"), Err(Said::message("`pa` may be `Pa` or `pA`: type the unit as it is written".to_owned())));
    assert_eq!(value::typed_value(&volts, "6 volts"), Ok(json!("6 volts")));
}

/// A `numeric` with a `format:` shows the text the runtime wrote with it, and steps its last digit shown (ide.md 3, decision
/// 45 of the owner): `"0.23 kV"` up is `"0.24 kV"`, sent as a value typed is; `"1.20"` up is `1.21`, a number. A text that
/// does not read as a number (a letter of hexadecimal) steps the value. Without a text, the value as JSON writes it.
#[test]
fn a_numeric_with_a_format_shows_and_steps_its_text() {
    let with = |value: Value, text: Option<&str>| Element { text: text.map(str::to_owned), ..element("numeric", true, Some(value)) };
    assert_eq!(value::shown(&with(json!("230.0 V"), Some("0.23 kV"))), "0.23 kV");
    assert_eq!(value::shown(&with(json!(1.2), None)), "1.2");
    assert_eq!(value::step_shown(&with(json!("230.0 V"), Some("0.23 kV")), true), Some(json!("0.24 kV")));
    assert_eq!(value::step_shown(&with(json!(1.2), Some("1.20")), true), Some(json!(1.21)));
    assert_eq!(value::step_shown(&with(json!(1.2), Some("  1.20")), false), Some(json!(1.19)), "a width pads it");
    assert_eq!(value::step_shown(&with(json!(31), Some("0x1f")), true), Some(json!(32)));
    // Another base is no decimal of the value: 5 written `101` with `b` goes to 6; a sign is no part of the number.
    assert_eq!(value::step_shown(&with(json!(5), Some("101")), true), Some(json!(6)));
    assert_eq!(value::step_shown(&with(json!(1.5), Some("+1.50")), true), Some(json!(1.51)));
    // An integer steps by one, whatever decimals its format shows: `3` shown `3.00` goes to `4`, `"3 V"` to `"4 V"`.
    assert_eq!(value::step_shown(&with(json!(3), Some("3.00")), true), Some(json!(4)));
    assert_eq!(value::step_shown(&with(json!("3 V"), Some("3.00 V")), true), Some(json!("4 V")));
    assert_eq!(value::step_shown(&with(json!(1.2), None), true), Some(json!(1.3)));
}

/// The text a field starts from (ide.md 3, #614), worked out from the rule: the text of its `format:` when it is its value
/// in decimal (`230.03 V` of 230.0312 V, within half its last digit; `500.0 mV` of 0.5 V, another unit); otherwise its value
/// as JSON writes it: `5` for `101` in base 2, `12.0` for `*****12` filled, `500 mV` for an integer shown `0.5 V`; nothing
/// for a value cut by its report; and the value of a `text_box`, which has no format.
#[test]
fn a_field_starts_from_a_text_that_reads_as_its_value() {
    let shown_as = |value: Value, text: &str| Element { text: Some(text.to_owned()), ..element("numeric", true, Some(value)) };
    assert_eq!(value::to_correct(&shown_as(json!("230.0312 V"), "230.03 V")), "230.03 V");
    assert_eq!(value::to_correct(&shown_as(json!("0.5 V"), "500.0 mV")), "500.0 mV");
    assert_eq!(value::to_correct(&shown_as(json!(5), "101")), "5");
    assert_eq!(value::to_correct(&shown_as(json!(12.0), "*****12")), "12.0");
    assert_eq!(value::to_correct(&shown_as(json!("500 mV"), "0.5 V")), "500 mV");
    let cut = element("text_box", true, Some(json!({ "$head": "ASRL", "$len": 5_000_000 })));
    assert_eq!(value::to_correct(&cut), "");
    assert_eq!(value::to_correct(&element("text_box", true, Some(json!("ASRL3::INSTR")))), "ASRL3::INSTR");
}
