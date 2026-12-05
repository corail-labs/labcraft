//! The store alone, its changes given by hand; the expected values are worked out by hand from architecture 13.3 and
//! commands.md 9.9.

use std::sync::Arc;

use labcraft_ir::ElementId;

use super::{PanelStore, points_of};
use crate::run::SetBy;
use crate::value::{Grid, Items, Value};

fn numbers(values: &[f64]) -> Value {
    Value::Array(Arc::new(Items::new(values.iter().copied().map(Value::F64).collect())))
}

/// A `numeric` and a `chart` of `keeps` points, both from 0.
fn store(keeps: usize) -> PanelStore {
    let store = PanelStore::default();
    store.start(0, vec![(Some(Value::F64(0.0)), None), (Some(Value::F64(0.0)), Some(keeps))], &mut Vec::new());
    store
}

fn f64_of(value: Option<&Value>) -> f64 {
    match value {
        Some(Value::F64(x)) => *x,
        other => panic!("not an f64: {other:?}"),
    }
}

#[test]
fn a_history_of_values_of_no_point_keeps_at_most_history_values() {
    // An empty array adds no point: the history still keeps no more than `history:` values, here 3 of the 10.
    let store = store(3);
    let mut gone = Vec::new();
    for at in 0..10 {
        store.set(ElementId(1), numbers(&[]), at, SetBy::Program, &mut gone);
    }
    let points = store.read(0, usize::MAX).elements[1].points.clone().unwrap();
    assert_eq!((points.kept, points.added.len()), (3, 3));
    // The value it started with, then the 7 oldest empty arrays.
    assert_eq!(gone.len(), 1 + 7 + 10);
}

#[test]
fn a_read_stops_past_its_room_and_says_more() {
    let store = store(3);
    let read = store.read(0, 0);
    // The first element always, then the room is spent.
    assert_eq!((read.elements.len(), read.more), (1, true));
    let read = store.read(0, usize::MAX);
    assert_eq!((read.elements.len(), read.more), (2, false));
}

#[test]
fn a_read_from_0_gives_every_element_in_the_order_of_the_panel() {
    let store = store(3);
    let read = store.read(0, usize::MAX);
    // Each starting value is a change of its own: 1, then 2.
    assert_eq!(read.seq, 2);
    assert!(!read.ended);
    let elements: Vec<(u32, Option<i64>, u64)> = read.elements.iter().map(|changed| (changed.element.0, changed.at, changed.seq)).collect();
    assert_eq!(elements, [(0, None, 1), (1, None, 2)], "never set: no time");
    assert!(read.elements[0].points.is_none(), "a numeric has no history");
    let points = read.elements[1].points.clone().unwrap();
    assert_eq!((points.added.len(), points.from_start, points.kept), (1, true, 1), "a chart starts from its starting value");
}

#[test]
fn each_element_comes_once_with_its_last_value() {
    let store = store(3);
    let since = store.read(0, usize::MAX).seq;
    let mut gone = Vec::new();
    for step in 1..=10 {
        store.set(ElementId(0), Value::F64(f64::from(step)), i64::from(step) * 1000, SetBy::Program, &mut gone);
    }
    let read = store.read(since, usize::MAX);
    assert_eq!(read.elements.len(), 1, "the chart did not change");
    assert_eq!(f64_of(read.elements[0].value.as_ref()), 10.0);
    assert_eq!(read.elements[0].at, Some(10_000));
    assert_eq!(read.elements[0].by, Some(SetBy::Program));
    // 2 starting values, then 10 changes.
    assert_eq!(read.seq, 12);
    assert_eq!(gone.len(), 10, "each value replaced is given back to the memory of the run, the first starting one too");
    assert!(store.read(read.seq, usize::MAX).elements.is_empty(), "nothing changed since");
}

#[test]
fn a_chart_gives_the_values_added_since_and_keeps_its_history() {
    let store = store(3);
    let mut gone = Vec::new();
    store.set(ElementId(1), Value::F64(1.0), 0, SetBy::Program, &mut gone);
    let since = store.read(0, usize::MAX).seq;
    store.set(ElementId(1), Value::F64(2.0), 0, SetBy::Program, &mut gone);
    let read = store.read(since, usize::MAX);
    let points = read.elements[0].points.clone().unwrap();
    assert_eq!(points.added.iter().map(|point| f64_of(Some(point))).collect::<Vec<_>>(), [2.0]);
    assert!(!points.from_start, "the reader adds it to what it has");
    assert_eq!(points.kept, 3, "0, 1 and 2");
    // Five more: the history keeps the last 3 values, which are all newer than `since`.
    for x in [3.0, 4.0, 5.0, 6.0, 7.0] {
        store.set(ElementId(1), Value::F64(x), 0, SetBy::Program, &mut gone);
    }
    let points = store.read(since, usize::MAX).elements[0].points.clone().unwrap();
    assert_eq!(points.added.iter().map(|point| f64_of(Some(point))).collect::<Vec<_>>(), [5.0, 6.0, 7.0]);
    assert!(points.from_start, "what was added since is more than the history keeps: the reader takes the whole of it");
}

#[test]
fn a_history_keeps_its_points_of_each_curve_and_not_more() {
    assert_eq!(points_of(&Value::F64(1.0)), 1);
    assert_eq!(points_of(&numbers(&[1.0, 2.0, 3.0])), 3);
    let grid = Grid::new(vec![2, 4].into_boxed_slice(), vec![Value::F64(0.0); 8]).unwrap();
    assert_eq!(points_of(&Value::Grid(Arc::new(grid))), 4, "two curves of 4 points");
    let waveform = Value::Struct(Arc::from(vec![Value::F64(0.0), Value::F64(0.001), numbers(&[1.0; 5])]));
    assert_eq!(points_of(&waveform), 5, "its samples");

    // `history: 4`, arrays of 3 points: two arrays hold 6 points, and dropping the older would leave 3, short of 4.
    let store = store(4);
    let mut gone = Vec::new();
    for _ in 0..5 {
        store.set(ElementId(1), numbers(&[1.0, 2.0, 3.0]), 0, SetBy::Program, &mut gone);
    }
    assert_eq!(store.read(0, usize::MAX).elements[1].points.clone().unwrap().kept, 2);
    // An array of 10 points alone holds more than 4.
    store.set(ElementId(1), numbers(&[0.0; 10]), 0, SetBy::Program, &mut gone);
    assert_eq!(store.read(0, usize::MAX).elements[1].points.clone().unwrap().kept, 1);
}

#[test]
fn a_press_taken_by_a_read_shows_false_set_by_the_program() {
    let store = PanelStore::default();
    store.start(0, vec![(Some(Value::Bool(true)), None)], &mut Vec::new());
    let mut gone = Vec::new();
    store.take_press(ElementId(0), 5, &mut gone);
    let read = store.read(1, usize::MAX);
    assert!(matches!(read.elements[0].value, Some(Value::Bool(false))));
    assert_eq!((read.elements[0].at, read.elements[0].by), (Some(5), Some(SetBy::Program)));
}

#[test]
fn the_end_is_read_with_the_last_values() {
    let store = store(3);
    let mut gone = Vec::new();
    store.close(&mut gone);
    // What it holds no longer counts in the memory of the run: the two values, and the starting value of the history.
    assert_eq!(gone.len(), 3);
    let read = store.read(0, usize::MAX);
    assert!(read.ended);
    assert_eq!(read.elements.len(), 2, "kept for the readers");
}
