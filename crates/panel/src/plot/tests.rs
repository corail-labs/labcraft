//! The plots, with no window. Every expected value is worked out by hand from spec 10 and the constants of the module: a
//! `chart` or a `graph` of 320 by 200 has its curves from x = 44 (the gutter) to 312 (8 from the right edge), 268 wide.

use std::sync::Arc;

use labcraft_types::panel::{Rect, Size};
use serde_json::{Value, json};

use super::{history_rows, scale};
use crate::list::Shape;
use crate::{Element, Look, display_list};

fn element(kind: &str, value: Value, arguments: &[(&str, &str)]) -> Element {
    Element {
        name: "x".to_owned(),
        kind: kind.to_owned(),
        control: false,
        arguments: arguments.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect(),
        place: Rect { x: 0, y: 0, size: Size { width: 320, height: 200 } },
        value: Some(value),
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

fn polylines(shapes: &[Shape]) -> Vec<Vec<f32>> {
    shapes
        .iter()
        .filter_map(|shape| {
            if let Shape::Polyline { points, stroke } = shape {
                stroke.token.starts_with("panel.curve.").then(|| points.iter().map(|p| p.x).collect())
            } else {
                None
            }
        })
        .collect()
}

fn texts(shapes: &[Shape]) -> Vec<&str> {
    shapes.iter().filter_map(|shape| if let Shape::Text { text, .. } = shape { Some(text.as_str()) } else { None }).collect()
}

fn ticks(scale: &super::Scale) -> Vec<&str> {
    scale.ticks.iter().map(|(_, text)| text.as_str()).collect()
}

/// 100 units with a tick at least every 24: 4 steps at most. 0 to 10 in 4 is 2.5, so a step of 5.
#[test]
fn a_scale_steps_by_1_2_or_5_times_a_power_of_ten() {
    let tens = scale((0.0, 10.0), 100.0, 24.0);
    assert_eq!((tens.least, tens.most, ticks(&tens)), (0.0, 10.0, vec!["0", "5", "10"]));
    // 0.21 to 0.29 in 4 is 0.02: from 0.20 to 0.30, two decimals.
    let small = scale((0.21, 0.29), 100.0, 24.0);
    assert_eq!(ticks(&small), ["0.20", "0.22", "0.24", "0.26", "0.28", "0.30"]);
    // No value: 0 to 1, in steps of 0.5.
    assert_eq!(ticks(&scale((f64::INFINITY, f64::NEG_INFINITY), 100.0, 24.0)), ["0.0", "0.5", "1.0"]);
    // One value, 230: 207 to 253 (a tenth around it), 46 in 4 is 11.5, a step of 20.
    assert_eq!(ticks(&scale((230.0, 230.0), 100.0, 24.0)), ["200", "220", "240", "260"]);
    assert_eq!(ticks(&scale((-1.0, 1.0), 100.0, 24.0)), ["-1.0", "-0.5", "0.0", "0.5", "1.0"]);
}

/// A number adds a point, an array its values, an array of arrays a row per curve, a `waveform` its samples (spec 10).
#[test]
fn a_history_adds_each_value_set_to_its_curves() {
    let history = json!([1, "2.0 V", [3, 4], [[5, 6], [7]], { "t0": "1970-01-01T00:00:00Z", "dt": "0.001 s", "samples": [8, 9] }]);
    let (rows, unit) = history_rows(Some(&history));
    assert_eq!(rows, [vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 8.0, 9.0], vec![7.0]]);
    assert_eq!(unit, Some("V"));
}

/// `history: 3` keeps 3, 4 and 5, over a span of 2: at 44, 178 and 312.
#[test]
fn a_chart_keeps_its_last_history_points() {
    let shapes = display_list(&element("chart", json!([1, 2, 3, 4, 5]), &[("history", "3")]), Look::default());
    assert_eq!(polylines(&shapes), [vec![44.0, 178.0, 312.0]]);
}

/// The unit of the values is beside the label.
#[test]
fn a_chart_shows_its_unit() {
    let shapes = display_list(&element("chart", json!(["1.0 V", "2.0 V"]), &[]), Look::default());
    assert!(texts(&shapes).contains(&"V"));
}

/// 100,000 points over 268 units, 269 columns of a pixel: at most the first, the least, the most and the last of each.
#[test]
fn a_chart_of_100_000_points_draws_at_most_two_per_column() {
    let history: Vec<Value> = (0..100_000).map(|i| json!(((i as f64) / 50.0).sin())).collect();
    let shapes = display_list(&element("chart", Value::Array(history), &[("history", "100000")]), Look::default());
    let lines = polylines(&shapes);
    assert_eq!(lines.len(), 1);
    assert!(lines.iter().map(Vec::len).sum::<usize>() <= 4 * 269, "{}", lines[0].len());
    // The sine reaches 1 and -1 within 1e-4: the scale goes from -1 to 1, from y = 192 (200 less the inset of 8) up to 26
    // (the label of 18 and the inset), and the line reaches both.
    let ys: Vec<f32> = shapes
        .iter()
        .filter_map(|shape| if let Shape::Polyline { points, .. } = shape { Some(points) } else { None })
        .flatten()
        .map(|p| p.y)
        .collect();
    let (top, bottom) = ys.iter().fold((f32::MAX, f32::MIN), |(top, bottom), y| (top.min(*y), bottom.max(*y)));
    assert!((top - 26.0).abs() < 0.1 && (bottom - 192.0).abs() < 0.1, "{top} {bottom}");
}

/// A value that is no number cuts the curve; a point alone is a dot.
#[test]
fn a_value_that_is_no_number_cuts_a_curve() {
    let shapes = display_list(&element("chart", json!([1, "nan", 2]), &[]), Look::default());
    let dots = shapes.iter().filter(|shape| matches!(shape, Shape::Circle { fill: Some(token), .. } if token.starts_with("panel.curve."))).count();
    assert_eq!((polylines(&shapes).len(), dots), (0, 2));
}

/// A struct: its first field is x, named under the curves with its unit; each other a curve, named in the legend, drawn on
/// the points it shares with x.
#[test]
fn a_graph_of_a_struct_names_its_axes() {
    let value = json!({ "time": ["0.0 s", "1.0 s", "2.0 s"], "voltage": ["1.0 V", "2.0 V"], "current": [0.1, 0.2, 0.3] });
    let shapes = display_list(&element("graph", value, &[]), Look::default());
    let shown = texts(&shapes);
    for text in ["time (s)", "voltage (V)", "current"] {
        assert!(shown.contains(&text), "{text}: {shown:?}");
    }
    let lines = polylines(&shapes);
    assert_eq!(lines.iter().map(Vec::len).collect::<Vec<_>>(), [2, 3]);
}

/// A `[f64; 2]`: its first row is x, with no name. An x that does not grow is drawn in its order: 0 to 2 in steps of 0.5
/// over 268, so 0 at 44, 2 at 312, 1 at 178.
#[test]
fn a_graph_whose_x_does_not_grow_is_drawn_in_order() {
    let shapes = display_list(&element("graph", json!([[0, 2, 1], [0, 1, 2]]), &[]), Look::default());
    assert_eq!(polylines(&shapes), [vec![44.0, 312.0, 178.0]]);
}

/// An assistive technology reads the last value of a `chart`, and what a `graph` holds.
#[test]
fn a_plot_is_read_as_its_last_value() {
    assert_eq!(super::last_value(&json!([1, "2.0 V"])), "2.0 V");
    assert_eq!(super::summary(&json!([[0, 1, 2], [3, 4, 5]])), "1 curve, 3 points");
}

/// Each tick is written exactly, from its whole number of steps: 50000.01 to 50000.05 in 6 is 0.0067, a step of 0.01; 0.00001
/// to 0.00003 in 6 is 3.3e-6, a step of 5e-6, written with its exponent and no noise of the floats.
#[test]
fn a_tick_is_written_exactly() {
    assert_eq!(ticks(&scale((50000.01, 50000.05), 166.0, 24.0)), ["50000.01", "50000.02", "50000.03", "50000.04", "50000.05"]);
    let small = scale((0.00001, 0.00003), 166.0, 24.0);
    assert!(small.ticks.len() >= 5);
    for (at, written) in &small.ticks {
        let read: f64 = written.parse().unwrap();
        assert!(written.ends_with("e-6") && written.len() <= 5 && (read - at).abs() < 1e-18, "{written} for {at}");
    }
}

/// A range as wide as the floats, or a value too small to pad, never gives a point that is not a number.
#[test]
fn a_range_at_the_ends_of_the_floats_draws_numbers() {
    for (least, most) in [(-1e308, 1e308), (1e-323, 1e-323)] {
        let shown = scale((least, most), 166.0, 24.0);
        for x in [least, most] {
            assert!(shown.at(x, (0.0, 100.0)).is_finite(), "{least} {most}");
        }
        assert!(shown.ticks.iter().all(|(at, _)| at.is_finite()));
    }
}

/// `history:` is read as `check` reads an integer: `0x10` is 16.
#[test]
fn history_is_an_integer_of_the_language() {
    let shapes = display_list(&element("chart", Value::Array((0..40).map(Value::from).collect()), &[("history", "0x10")]), Look::default());
    assert_eq!(polylines(&shapes).iter().map(Vec::len).collect::<Vec<_>>(), [16]);
}

/// A value set of a hundred rows draws 64 curves at most.
#[test]
fn a_plot_draws_a_bounded_number_of_curves() {
    let rows: Vec<Value> = (0..100).map(|i| json!([i])).collect();
    let shapes = display_list(&element("chart", json!([rows]), &[]), Look::default());
    let curves = shapes.iter().filter(|shape| matches!(shape, Shape::Circle { fill: Some(token), .. } if token.starts_with("panel.curve."))).count();
    assert_eq!(curves, 64);
}

/// The last value of a `chart` is the last point of each curve of its last value set, not the whole set.
#[test]
fn the_last_value_of_a_chart_is_its_last_point() {
    assert_eq!(super::last_value(&json!([{ "t0": "1970-01-01T00:00:00Z", "dt": "0.001 s", "samples": ["1.0 V", "3.0 V"] }])), "3.0 V");
    assert_eq!(super::last_value(&json!([[[1, 2], [3, 4]]])), "2, 4");
}

/// A `[f64; 2]` with units has no names: the unit of x under the curves, that of the curves beside the label.
#[test]
fn a_graph_of_rows_shows_its_units() {
    let shapes = display_list(&element("graph", json!([["0.0 s", "1.0 s"], ["1.0 V", "2.0 V"]]), &[]), Look::default());
    let shown = texts(&shapes);
    assert!(shown.contains(&"s") && shown.contains(&"V"), "{shown:?}");
}

/// A sensor that gives `nan` every other reading, 100,000 times: the cuts inside a column are narrower than a pixel, so the
/// list keeps the size of the widget.
#[test]
fn values_that_are_no_numbers_keep_the_list_bounded() {
    let history: Vec<Value> = (0..100_000).map(|i| if i % 2 == 0 { json!(i % 7) } else { json!("nan") }).collect();
    let shapes = display_list(&element("chart", Value::Array(history), &[("history", "100000")]), Look::default());
    assert!(shapes.len() < 4 * 269 + 40, "{}", shapes.len());
}

/// Noise around 0 ending on 0.5, many points per column: the line ends on the last value. Values from -1 to 1 make a scale
/// from -1 to 1 over 166 units, from y = 192 up to 26, so 0.5 is at 192 - 0.75 × 166 = 67.5.
#[test]
fn the_line_of_a_chart_ends_on_its_last_value() {
    let mut history: Vec<Value> = (0..10_000).map(|i| json!(if i % 2 == 0 { 1.0 } else { -1.0 })).collect();
    history.push(json!(0.5));
    let shapes = display_list(&element("chart", Value::Array(history), &[("history", "10001")]), Look::default());
    let end = shapes.iter().rev().find_map(|shape| if let Shape::Polyline { points, .. } = shape { points.last().copied() } else { None }).unwrap();
    assert!((end.y - 67.5).abs() < 0.01 && (end.x - 312.0).abs() < 0.01, "{end:?}");
}
