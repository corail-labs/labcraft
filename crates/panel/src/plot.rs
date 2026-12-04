//! The plots of the panel (spec 10): a `chart`, values over time, and a `graph`, curves over one x. Both draw in the box of
//! their element: the label, and the legend of a `graph` beside it, on the first line; under it, a ground of an indicator,
//! with the ticks of y in a gutter on its left, those of x under the curves for a `graph`, and the grid at the ticks.
//!
//! A `chart` gets its history from the host, which takes it from the run (architecture 13.3; `run.panel`, commands.md
//! 9.9): `Element.value` is then a JSON array of the values set, oldest first, each as `ui.set` wrote it, its starting value
//! too (`[0.0]`). A curve of many points draws at most four points per pixel of its width, the first, the least, the most
//! and the last of the points behind each column (architecture 13.4), so a display list has the size of the widget, not of
//! the history.

use labcraft_types::integer;
use labcraft_types::panel::{Argument, Takes, kind};
use serde_json::Value;

use crate::Element;
use crate::list::{Align, Area, Point, Shape, Token, area, point, stroke};
use crate::value;
use crate::widgets::{LABEL, LABEL_SIZE, label, text, under_label};

/// The size of the text of a tick, and of the legend.
const TICK_SIZE: f32 = 10.0;
/// The gutter of the ticks of y, on the left of the curves.
const GUTTER: f32 = 44.0;
/// The row of the ticks of x of a `graph`, under the curves.
const X_ROW: f32 = 14.0;
/// The room around the curves, inside the ground.
const INSET: f32 = 8.0;
/// The least room between two ticks of y.
const Y_GAP: f32 = 24.0;
/// The least room between two ticks of x.
const X_GAP: f32 = 56.0;
/// The width of a curve, and the radius of a point that stands alone.
const CURVE: f32 = 1.5;
/// The colours of the curves, in order, again from the first past the sixth (notation 8).
const CURVES: [Token; 6] = ["panel.curve.1", "panel.curve.2", "panel.curve.3", "panel.curve.4", "panel.curve.5", "panel.curve.6"];
/// The width of a character of a text of the panel, against its size: a rough measure, to share a line between texts.
const CHARACTER: f32 = 0.6;
/// The most curves a plot draws, and the least room of an entry of its legend: what a hostile value draws stays bounded.
const MOST_CURVES: usize = 64;
const LEGEND_ENTRY: f32 = 32.0;

/// A curve: its name for the legend, and its points, x then y; a y that is no number (`nan`, `inf`) cuts it.
#[derive(Clone, Debug, Default, PartialEq)]
struct Curve {
    name: Option<String>,
    points: Vec<(f64, f64)>,
}

/// What a plot draws: its curves, the unit of y of a `chart`, the name and unit of x of a `graph`, and the span of x of a
/// `chart`: its `history:`, from 0, the first point on the left.
#[derive(Clone, Debug, Default, PartialEq)]
struct Plot<'a> {
    curves: Vec<Curve>,
    y_unit: Option<&'a str>,
    x_title: Option<String>,
    span: Option<f64>,
}

/// A `chart`: the last `history:` points of each curve, the first on the left of the ground, which fills to the right and
/// then scrolls; the unit of y beside the label.
pub fn chart(element: &Element, (width, height): (f32, f32)) -> Vec<Shape> {
    let history = history(element);
    let (rows, y_unit) = history_rows(element.value.as_ref());
    let curves = rows
        .into_iter()
        .map(|row| {
            let skip = row.len().saturating_sub(history);
            Curve { name: None, points: row.into_iter().skip(skip).enumerate().map(|(i, y)| (i as f64, y)).collect() }
        })
        .collect();
    let span = history.saturating_sub(1).max(1) as f64;
    draw(element, Plot { curves, y_unit, x_title: None, span: Some(span) }, (width, height))
}

/// A `graph`: its curves over its x, both scaled to what they hold, the names of the fields in the legend with their units,
/// and the name of x under the curves.
pub fn graph(element: &Element, (width, height): (f32, f32)) -> Vec<Shape> {
    draw(element, curves(element.value.as_ref()), (width, height))
}

/// What an assistive technology reads for a `chart` (ide.md 3, an image with its last value): the last point of each curve
/// of its last value set.
pub fn last_value(history: &Value) -> String {
    let last = match history {
        Value::Array(history) => history.last(),
        one => Some(one),
    };
    let last = match last {
        Some(Value::Object(fields)) => fields.get("samples"),
        other => other,
    };
    match last {
        Some(Value::Array(items)) if items.iter().any(Value::is_array) => {
            items.iter().filter_map(|row| array(row).last()).map(value::text).collect::<Vec<_>>().join(", ")
        }
        Some(Value::Array(items)) => items.last().map(value::text).unwrap_or_default(),
        Some(one) => value::text(one),
        None => String::new(),
    }
}

/// What an assistive technology reads for a `graph`: how many curves, and how many points they draw.
pub fn summary(shown: &Value) -> String {
    let plot = curves(Some(shown));
    let points: usize = plot.curves.iter().map(|curve| curve.points.iter().filter(|point| drawn(point)).count()).sum();
    let plural = |n: usize, word: &str| format!("{n} {word}{}", if n == 1 { "" } else { "s" });
    format!("{}, {}", plural(plot.curves.len(), "curve"), plural(points, "point"))
}

/// Whether a point is drawn: its x and its y are numbers.
fn drawn(&(x, y): &(f64, f64)) -> bool {
    x.is_finite() && y.is_finite()
}

/// The argument `history:` of the table of the kinds, and its least and its most.
fn history_argument() -> Option<(&'static Argument, i64, i64)> {
    let argument = kind("chart")?.argument("history")?;
    match argument.takes {
        Takes::Integer { least, most } => Some((argument, least, most)),
        _ => None,
    }
}

/// The `history:` of a `chart`: its argument, within the bounds of the table, or the default of the table (spec 10).
fn history(element: &Element) -> usize {
    let Some((argument, least, most)) = history_argument() else { return 1 };
    // As `check` reads it: an integer of the language, `100_000` or `0x400` as well as `500`.
    let read = |written: &str| {
        let written = written.trim();
        let (negative, digits) = written.strip_prefix('-').map_or((false, written), |digits| (true, digits));
        integer::value(negative, digits).filter(|n| (i128::from(least)..=i128::from(most)).contains(n))
    };
    element.argument("history").and_then(read).or_else(|| argument.default.and_then(read)).and_then(|n| usize::try_from(n).ok()).unwrap_or(1)
}

/// The elements of an array, none for another value.
fn array(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], Vec::as_slice)
}

/// The values of each curve of a history, in order, and the unit of the first value that has one. A number adds a point to
/// the first curve, an array of numbers its values in order, an array of arrays one row per curve, a `waveform` its samples
/// (spec 10). A history that is no array is one value set.
fn history_rows(history: Option<&Value>) -> (Vec<Vec<f64>>, Option<&str>) {
    let mut rows: Vec<Vec<f64>> = Vec::new();
    let mut unit = None;
    let mut add = |row: usize, value| {
        if row >= MOST_CURVES {
            return;
        }
        let (y, its_unit) = number(value);
        unit = unit.or(its_unit);
        if rows.len() <= row {
            rows.resize_with(row + 1, Vec::new);
        }
        if let Some(curve) = rows.get_mut(row) {
            curve.push(y);
        }
    };
    let set = match history {
        Some(Value::Array(values)) => values.as_slice(),
        Some(one) => std::slice::from_ref(one),
        None => &[],
    };
    for entry in set {
        let entry = if let Value::Object(fields) = entry { fields.get("samples").unwrap_or(&Value::Null) } else { entry };
        match entry {
            Value::Array(items) if items.iter().any(Value::is_array) => {
                for (row, items) in items.iter().enumerate() {
                    array(items).iter().for_each(|item| add(row, item));
                }
            }
            Value::Array(items) => items.iter().for_each(|item| add(0, item)),
            Value::Number(_) | Value::String(_) => add(0, entry),
            _ => {}
        }
    }
    (rows, unit)
}

/// The columns of a `graph`: the fields of a struct with their names, or the rows of an array.
fn columns(value: Option<&Value>) -> Vec<(Option<&str>, &[Value])> {
    match value {
        Some(Value::Object(fields)) => fields.iter().map(|(name, field)| (Some(name.as_str()), array(field))).collect(),
        Some(Value::Array(rows)) => rows.iter().map(|row| (None, array(row))).collect(),
        _ => Vec::new(),
    }
}

/// The curves of a `graph`: a struct whose first field is x and each other a curve, named; or an array of rows, the first
/// x. A curve is drawn on the points it shares with x (spec 10). The curves of a struct are named with their units in the
/// legend, and x under the curves; those of an array, which have no names, have the unit of x there and that of the first
/// curve that has one beside the label, as a `chart`.
fn curves(value: Option<&Value>) -> Plot<'_> {
    let columns = columns(value);
    let Some(((x_name, x_values), others)) = columns.split_first() else { return Plot::default() };
    let (xs, x_unit) = numbers(x_values);
    let x_title = match x_name {
        Some(name) => Some(titled(name, x_unit)),
        None => x_unit.map(str::to_owned),
    };
    let mut plot = Plot { x_title, ..Plot::default() };
    for (name, values) in others.iter().take(MOST_CURVES) {
        let (ys, unit) = numbers(values);
        if name.is_none() {
            plot.y_unit = plot.y_unit.or(unit);
        }
        plot.curves.push(Curve { name: name.map(|name| titled(name, unit)), points: xs.iter().copied().zip(ys).collect() });
    }
    plot
}

/// A name with its unit, as an axis or a legend writes it: `time (s)`, or `time` without one.
fn titled(name: &str, unit: Option<&str>) -> String {
    unit.map_or(name.to_owned(), |unit| format!("{name} ({unit})"))
}

/// The numbers of an array, each as `number` reads it, and the unit of the first that has one.
fn numbers(values: &[Value]) -> (Vec<f64>, Option<&str>) {
    let mut unit = None;
    let numbers = values
        .iter()
        .map(|value| {
            let (x, its_unit) = number(value);
            unit = unit.or(its_unit);
            x
        })
        .collect();
    (numbers, unit)
}

/// A number in the JSON of commands.md 5: a number, or a string, `"230.03 V"`, `"nan"`, `"-inf"`, with its unit. What is no
/// number is NaN, which cuts a curve.
fn number(value: &Value) -> (f64, Option<&str>) {
    match value {
        Value::Number(number) => (number.as_f64().unwrap_or(f64::NAN), None),
        Value::String(written) => {
            let (number, unit) = value::split_unit(written);
            (number.parse().unwrap_or(f64::NAN), unit)
        }
        _ => (f64::NAN, None),
    }
}

/// The scale of an axis: its least and its most, and its ticks with their texts.
#[derive(Clone, Debug, PartialEq)]
struct Scale {
    least: f64,
    most: f64,
    ticks: Vec<(f64, String)>,
}

impl Scale {
    /// Where `x` is between `from` and `to`, the ends of the axis on the screen.
    fn at(&self, x: f64, (from, to): (f32, f32)) -> f32 {
        // In halves, so that a span as wide as the floats does not overflow.
        let part = (x / 2.0 - self.least / 2.0) / (self.most / 2.0 - self.least / 2.0);
        from + (to - from) * part as f32
    }
}

/// The scale of the values from `least` to `most` over `room` units of the screen, with a tick at least every `gap`: steps
/// of 1, 2 or 5 times a power of ten, the ends on a tick; 0 to 1 with no value; a value alone in the middle. Each tick is
/// written exactly, from the whole number of steps it is. A range that no step divides (too wide or too narrow for the
/// floats) has no ticks.
fn scale((least, most): (f64, f64), room: f32, gap: f32) -> Scale {
    let (least, most) = match (least.is_finite() && most.is_finite() && least <= most, least == most) {
        (false, _) => (0.0, 1.0),
        (true, true) => {
            let pad = if least == 0.0 { 1.0 } else { least.abs() / 10.0 };
            (least - pad, most + pad)
        }
        (true, false) => (least, most),
    };
    let count = (room / gap).floor().max(1.0) as f64;
    let raw = (most / count - least / count).max(f64::MIN_POSITIVE);
    let mut power = raw.log10().floor() as i32;
    let times = match [1, 2, 5].into_iter().find(|times| f64::from(*times) * 10_f64.powi(power) >= raw) {
        Some(times) => times,
        None => {
            power += 1;
            1
        }
    };
    let step = f64::from(times) * 10_f64.powi(power);
    let (first, last) = ((least / step).floor(), (most / step).ceil());
    if !(step.is_finite() && step > 0.0 && first < last && last - first <= 100.0) {
        let (least, most) = if least < most { (least, most) } else { (least - 1.0, most + 1.0) };
        return Scale { least, most, ticks: Vec::new() };
    }
    let ticks = (0..=(last - first) as i64)
        .map(|i| {
            let whole = first as i64 + i;
            ((first + i as f64) * step, decimal(whole.saturating_mul(i64::from(times)), power))
        })
        .collect();
    Scale { least: first * step, most: last * step, ticks }
}

/// The text of `whole` times ten to the `power`, exactly: `15` and -1 give `1.5`, `3` and -5 `3e-5`, `12` and 6 `12e6`.
fn decimal(whole: i64, power: i32) -> String {
    if whole == 0 && !(-4..=-1).contains(&power) {
        return "0".to_owned();
    }
    match power {
        0..=5 => format!("{whole}{}", "0".repeat(power.unsigned_abs() as usize)),
        -4..=-1 => {
            let places = power.unsigned_abs() as usize;
            let digits = format!("{:0width$}", whole.unsigned_abs(), width = places + 1);
            let (units, fraction) = digits.split_at(digits.len() - places);
            format!("{}{units}.{fraction}", if whole < 0 { "-" } else { "" })
        }
        _ => format!("{whole}e{power}"),
    }
}

/// The least and the most of the x and of the y of the points that are drawn.
fn bounds<'p>(points: impl Iterator<Item = &'p (f64, f64)>) -> ((f64, f64), (f64, f64)) {
    let none = (f64::INFINITY, f64::NEG_INFINITY);
    let widen = |(least, most): (f64, f64), v: f64| (least.min(v), most.max(v));
    points.filter(|point| drawn(point)).fold((none, none), |(xs, ys), &(x, y)| (widen(xs, x), widen(ys, y)))
}

/// A rough width of a text on the panel, to share a line between texts; the painter cuts each at the width it is given.
fn measure(text: &str, size: f32) -> f32 {
    text.chars().count() as f32 * size * CHARACTER
}

/// The plot of an element in its box.
fn draw(element: &Element, plot: Plot<'_>, (width, height): (f32, f32)) -> Vec<Shape> {
    let mut shapes = first_line(element, &plot, width);
    // The ground, and the curves in it, the gutter of y on their left and the row of x under them.
    let ground = under_label(width, height);
    shapes.push(Shape::Rect { area: ground, radius: 4.0, fill: Some("panel.readout"), stroke: None });
    let x_row = if plot.span.is_none() { X_ROW } else { 0.0 };
    let height = (ground.height - 2.0 * INSET - x_row).max(1.0);
    let (x_bounds, y_bounds) = bounds(plot.curves.iter().flat_map(|curve| curve.points.iter()));
    let y = scale(y_bounds, height, Y_GAP);
    // The gutter holds the longest tick of y, up to two fifths of the ground.
    let gutter = y.ticks.iter().map(|(_, written)| measure(written, TICK_SIZE) + 10.0).fold(GUTTER, f32::max).min((ground.width * 0.4).max(GUTTER));
    let inside = area(ground.x + gutter, ground.y + INSET, (ground.width - gutter - INSET).max(1.0), height);
    let x = match plot.span {
        Some(span) => Scale { least: 0.0, most: span, ticks: Vec::new() },
        None => scale(x_bounds, inside.width, X_GAP),
    };
    for (at, written) in &y.ticks {
        let level = y.at(*at, (inside.y + inside.height, inside.y));
        shapes.push(Shape::Line { from: point(inside.x, level), to: point(inside.x + inside.width, level), stroke: stroke("panel.grid", 1.0) });
        shapes.push(text(point(inside.x - 4.0, level), Align::End, TICK_SIZE, "panel.label", written, gutter - 6.0));
    }
    x_ticks(&mut shapes, &x, plot.x_title.as_deref(), inside);
    for (curve, token) in plot.curves.iter().zip(CURVES.iter().cycle()) {
        trace(&mut shapes, &curve.points, (&x, &y), inside, token);
    }
    shapes
}

/// The first line of a plot: the label, then on its right the unit of a `chart` or the legend of a `graph`.
fn first_line(element: &Element, plot: &Plot<'_>, width: f32) -> Vec<Shape> {
    let middle = LABEL / 2.0 - 1.0;
    let entries = (width * 0.6 / LEGEND_ENTRY) as usize;
    let legend: Vec<(Token, &str)> = plot
        .curves
        .iter()
        .zip(CURVES.iter().cycle())
        .filter_map(|(curve, token)| curve.name.as_deref().map(|name| (*token, name)))
        .take(entries)
        .collect();
    let room = match plot.y_unit {
        Some(unit) => measure(unit, LABEL_SIZE),
        None => legend.iter().map(|(_, name)| 16.0 + measure(name, TICK_SIZE) + 8.0).sum(),
    }
    .min(width * 0.6);
    let mut shapes = vec![label(element, width - room - 8.0)];
    if let Some(unit) = plot.y_unit {
        shapes.push(text(point(width, middle), Align::End, LABEL_SIZE, "panel.label", unit, room));
    }
    let share = room / legend.len().max(1) as f32;
    for (n, (token, name)) in legend.iter().enumerate() {
        let start = width - room + n as f32 * share;
        shapes.push(Shape::Line { from: point(start, middle), to: point(start + 12.0, middle), stroke: stroke(token, 2.0) });
        shapes.push(text(point(start + 16.0, middle), Align::Start, TICK_SIZE, "panel.label", name, share - 20.0));
    }
    shapes
}

/// The ticks of x of a `graph`, with the grid, under the curves: each written in its middle where it runs neither into the
/// name of x at the end of the row nor past it; with no name, the tick at the right end ends there.
fn x_ticks(shapes: &mut Vec<Shape>, x: &Scale, title: Option<&str>, inside: Area) {
    let row = inside.y + inside.height + INSET / 2.0 + X_ROW / 2.0;
    let end = inside.x + inside.width;
    let title = title.map(|title| (title, measure(title, TICK_SIZE).min(inside.width)));
    let free = end - title.map_or(0.0, |(_, room)| room + 8.0);
    for (at, written) in &x.ticks {
        let place = x.at(*at, (inside.x, end));
        shapes.push(Shape::Line { from: point(place, inside.y), to: point(place, inside.y + inside.height), stroke: stroke("panel.grid", 1.0) });
        if place + measure(written, TICK_SIZE) / 2.0 <= free {
            shapes.push(text(point(place, row), Align::Middle, TICK_SIZE, "panel.label", written, X_GAP));
        } else if title.is_none() && place >= end - 0.5 {
            shapes.push(text(point(place, row), Align::End, TICK_SIZE, "panel.label", written, X_GAP));
        }
    }
    if let Some((title, room)) = title {
        shapes.push(text(point(end, row), Align::End, TICK_SIZE, "panel.label", title, room));
    }
}

/// The shapes of a curve: a line through its points, cut where a point is not drawn, a point alone as a dot. Where x grows,
/// each column of a pixel keeps at most four of its points, in their order: the first, the least, the most and the last,
/// so that the line ends on the last value; and a cut counts only between two columns, so that the list has the size of
/// the widget. Where x does not grow, the first points are drawn, as many as the most of a `history:`.
fn trace(shapes: &mut Vec<Shape>, points: &[(f64, f64)], (x, y): (&Scale, &Scale), inside: Area, token: Token) {
    let grows = points.windows(2).all(|pair| matches!(pair, [(a, _), (b, _)] if a <= b));
    let most = if grows { points.len() } else { history_argument().and_then(|(_, _, most)| usize::try_from(most).ok()).unwrap_or(0) };
    let at = |(px, py): (f64, f64)| point(x.at(px, (inside.x, inside.x + inside.width)), y.at(py, (inside.y + inside.height, inside.y)));
    let mut piece: Vec<Point> = Vec::new();
    let end = |piece: &mut Vec<Point>, shapes: &mut Vec<Shape>| match piece.len() {
        0 => {}
        1 => {
            if let Some(center) = piece.pop() {
                shapes.push(Shape::Circle { center, radius: CURVE, fill: Some(token), stroke: None });
            }
        }
        _ => shapes.push(Shape::Polyline { points: std::mem::take(piece), stroke: stroke(token, CURVE) }),
    };
    let mut column: Option<Column> = None;
    let mut cut = false;
    for (i, &(px, py)) in points.iter().enumerate().take(most) {
        if !drawn(&(px, py)) {
            cut = true;
            continue;
        }
        let shown = at((px, py));
        if !grows {
            if std::mem::take(&mut cut) {
                end(&mut piece, shapes);
            }
            piece.push(shown);
            continue;
        }
        let pixel = shown.x.floor() as i64;
        match &mut column {
            Some(gathered) if gathered.pixel == pixel => gathered.add(i, shown),
            _ => {
                Column::flush(&mut column, &mut piece);
                if cut {
                    end(&mut piece, shapes);
                }
                column = Some(Column::new(pixel, i, shown));
            }
        }
        // A cut inside one column is narrower than a pixel: it is not drawn.
        cut = false;
    }
    Column::flush(&mut column, &mut piece);
    end(&mut piece, shapes);
}

/// The column of a pixel being gathered: its first, least, most and last points, each with where it comes in the curve.
struct Column {
    pixel: i64,
    first: (usize, Point),
    least: (usize, Point),
    most: (usize, Point),
    last: (usize, Point),
}

impl Column {
    fn new(pixel: i64, i: usize, shown: Point) -> Column {
        Column { pixel, first: (i, shown), least: (i, shown), most: (i, shown), last: (i, shown) }
    }

    /// Takes the point `i` of the curve, shown at `shown`: the last, and the least or the most when it is lower or higher.
    fn add(&mut self, i: usize, shown: Point) {
        // On the screen, y points down: the least value is the lowest point, the largest y.
        if shown.y > self.least.1.y {
            self.least = (i, shown);
        }
        if shown.y < self.most.1.y {
            self.most = (i, shown);
        }
        self.last = (i, shown);
    }

    /// Ends the column: its points go to the line, in their order, each once.
    fn flush(column: &mut Option<Column>, piece: &mut Vec<Point>) {
        if let Some(Column { first, least, most, last, .. }) = column.take() {
            let mut kept = [first, least, most, last];
            kept.sort_by_key(|(i, _)| *i);
            let mut before = None;
            for (i, shown) in kept {
                if before != Some(i) {
                    piece.push(shown);
                    before = Some(i);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
