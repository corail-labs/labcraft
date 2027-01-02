//! The shapes of a drawing put on the whole pixels of the screen (architecture 11.4): a wire, the edge of a node, a terminal that fall
//! between two pixels are spread over both, and look soft. Only what is painted moves, by a pixel at most: neither the drawing nor what
//! a click finds.
//!
//! One rule for all that touches ([`Pixels::line`]): a line goes to the middle of the pixel it falls in, or between two when it is an even
//! number of pixels wide. What stands on a wire, a terminal or a junction, goes where the wire goes ([`Ends`]).

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;

use egui::epaint::Shape as Painted2;
use labcraft_diagram::{Drawing, Shape, style};

/// The largest side of a shape that moves as one, in hundredths: a terminal, its bracket, a junction, a sign.
const SMALL: i64 = 800;
/// How far along its line an end of a wire is looked for from a small shape, in hundredths: that of a terminal from its bracket, or of
/// the line of a constant, which stops at the edge of the terminal.
const NEAR: i64 = 1200;
/// The shortest straight edge that goes to a pixel, in hundredths: shorter, it is a part of a curve, which follows its straight edges.
const STRAIGHT: i64 = 300;

/// The widest line, in pixels, that epaint paints as a thin one, without ends.
const THIN: f32 = 0.9;

/// What the shapes are tessellated at: the step of zoom and, once the zoom has settled, the pixels they go to.
#[derive(Clone)]
pub struct Scale {
    pub step: f32,
    pixels: Option<Pixels>,
}

impl Scale {
    /// The shapes where the drawing puts them.
    pub fn plain(step: f32) -> Scale {
        Scale { step, pixels: None }
    }

    /// The shapes on the pixels of a screen that has `pixels_per_point`.
    pub fn on_pixels(step: f32, pixels_per_point: f32, ends: Arc<Ends>) -> Scale {
        let per_unit = step * pixels_per_point;
        let pixels =
            (per_unit.is_finite() && per_unit > 0.0).then_some(Pixels { per_unit, per_point: pixels_per_point, ends, along: None, arm: None });
        Scale { step, pixels }
    }

    /// The same, the lines centred as the wire of this width that they follow: a halo.
    pub fn along(&self, width: Option<i64>) -> Scale {
        Scale { step: self.step, pixels: self.pixels.clone().map(|pixels| Pixels { along: width, ..pixels }) }
    }

    /// The same, the terminals on other lines: those that `over` gives, from those of the drawing.
    pub fn with_ends(&self, over: impl FnOnce(Arc<Ends>) -> Arc<Ends>) -> Scale {
        Scale { step: self.step, pixels: self.pixels.clone().map(|pixels| Pixels { ends: over(pixels.ends.clone()), ..pixels }) }
    }

    /// The same, for the shapes that the arm `arm` in tabs holds.
    pub fn in_arm(&self, arm: Option<usize>) -> Scale {
        Scale { step: self.step, pixels: self.pixels.clone().map(|pixels| Pixels { arm, ..pixels }) }
    }

    /// Where the wire that [`Scale::along`] gives passes, painted, when it passes at `(x, y)`.
    pub fn on_its_wire(&self, (x, y): (i64, i64)) -> (i64, i64) {
        match self.pixels.as_ref().and_then(|pixels| Some((pixels, pixels.along?))) {
            Some((pixels, width)) => (pixels.line(x, width), pixels.line(y, width)),
            None => (x, y),
        }
    }

    pub fn pixels(&self) -> Option<&Pixels> {
        self.pixels.as_ref()
    }

    /// The shapes as they are painted.
    pub fn fitted<'s>(&self, drawing: &Drawing, shapes: &'s [Shape]) -> Cow<'s, [Shape]> {
        match &self.pixels {
            None => Cow::Borrowed(shapes),
            Some(pixels) => Cow::Owned(pixels.fitted(drawing, shapes)),
        }
    }
}

/// An end of a line: where it is along it, how wide it is, and the arm in tabs that holds it ([`labcraft_diagram::Group::within`]).
type End = (i64, i64, Option<usize>);

/// The ends of the lines of a drawing and their widths, in hundredths: what a terminal or a junction there is centred on.
#[derive(Debug, Default)]
pub struct Ends {
    /// By height, the ends of the lines that go across, in order: where, and how wide.
    rows: HashMap<i64, Vec<End>>,
    /// By place across, the ends of those that go up or down.
    columns: HashMap<i64, Vec<End>>,
    under: Option<Arc<Ends>>,
}

impl Ends {
    pub fn of(drawing: &Drawing) -> Ends {
        Ends::of_shapes(drawing.groups.iter().flat_map(|group| group.shapes.iter().map(|shape| (shape, group.within))))
    }

    /// Those of `shapes`, drawn otherwise while a gesture lasts, then those of the drawing, `under`.
    pub fn over<'s>(shapes: impl Iterator<Item = &'s Shape>, under: Arc<Ends>) -> Ends {
        Ends { under: Some(under), ..Ends::of_shapes(shapes.map(|shape| (shape, None))) }
    }

    fn of_shapes<'s>(shapes: impl Iterator<Item = (&'s Shape, Option<usize>)>) -> Ends {
        let mut found = Ends::default();
        for (shape, arm) in shapes {
            match shape {
                Shape::Wire { points, style } => found.add(points, style.width, arm),
                // The line of a constant to its terminal.
                Shape::Poly { points, closed: false, paint } if points.len() == 2 => found.add(points, paint.width, arm),
                _ => {}
            }
        }
        for ends in found.rows.values_mut().chain(found.columns.values_mut()) {
            ends.sort_unstable();
            ends.dedup();
        }
        found
    }

    fn add(&mut self, points: &[(i64, i64)], width: i64, arm: Option<usize>) {
        for (&a, &b) in points.iter().zip(points.iter().skip(1)) {
            if a.1 == b.1 && a.0 != b.0 {
                self.rows.entry(a.1).or_default().extend([(a.0, width, arm), (b.0, width, arm)]);
            } else if a.0 == b.0 && a.1 != b.1 {
                self.columns.entry(a.0).or_default().extend([(a.1, width, arm), (b.1, width, arm)]);
            }
        }
    }

    /// The width of the line across whose end is the nearest to `(x, y)`, and that of the line up or down. At one place, as
    /// the arms in tabs share theirs, that of the arm `arm`, then the widest.
    fn at(&self, (x, y): (i64, i64), arm: Option<usize>) -> (Option<i64>, Option<i64>) {
        let nearest = |ends: Option<&Vec<End>>, from: i64| {
            let ends = ends?;
            let near = ends.get(ends.partition_point(|&(at, ..)| at < from - NEAR)..)?.iter().take_while(|&&(at, ..)| at <= from + NEAR);
            near.min_by_key(|&&(at, width, of)| ((at - from).abs(), of != arm, -width)).map(|&(_, width, _)| width)
        };
        let (row, column) = (nearest(self.rows.get(&y), x), nearest(self.columns.get(&x), y));
        match &self.under {
            Some(under) if row.is_none() && column.is_none() => under.at((x, y), arm),
            _ => (row, column),
        }
    }
}

/// A box drawn: each of its sides, from where and how long, and the width of its line.
struct Boxed {
    across: (i64, i64),
    down: (i64, i64),
    stroke: i64,
}

impl Boxed {
    fn holds(&self, (x, y): (i64, i64)) -> bool {
        let within = |(from, length): (i64, i64), at: i64| (from..=from.saturating_add(length)).contains(&at);
        within(self.across, x) && within(self.down, y)
    }
}

/// How many of the last boxes are looked at for the one around a shape, so that a drawing of thousands takes no longer: what a box holds
/// is drawn just after it.
const LAST: usize = 8;

/// The boxes drawn before a shape, which may hold it.
#[derive(Default)]
struct Boxes {
    all: Vec<Boxed>,
    /// The small squares on the edge of a structure, all drawn before their signs: their ranks in `all`, by the cells they are in.
    squares: HashMap<(i64, i64), Vec<usize>>,
}

/// The largest side of a small square.
fn square_side() -> i64 {
    2 * style::crossing()
}

impl Boxes {
    fn cell((x, y): (i64, i64)) -> (i64, i64) {
        let side = square_side().max(1);
        (x.div_euclid(side), y.div_euclid(side))
    }

    fn add(&mut self, added: Boxed) {
        let ((x, width), (y, height)) = (added.across, added.down);
        if width.max(height) <= square_side() {
            let (from, to) = (Boxes::cell((x, y)), Boxes::cell((x + width, y + height)));
            for cell in (from.0..=to.0).flat_map(|across| (from.1..=to.1).map(move |down| (across, down))) {
                self.squares.entry(cell).or_default().push(self.all.len());
            }
        }
        self.all.push(added);
    }

    /// The last small square around a point.
    fn square(&self, at: (i64, i64)) -> Option<&Boxed> {
        let ranks = self.squares.get(&Boxes::cell(at))?;
        ranks.iter().rev().take(LAST).filter_map(|&rank| self.all.get(rank)).find(|found| found.holds(at))
    }

    /// The last box around a point, of any size.
    fn around(&self, at: (i64, i64)) -> Option<&Boxed> {
        self.all.iter().rev().take(LAST).find(|found| found.holds(at))
    }
}

/// The pixels of the screen, from the corner of the drawing, itself on a whole one.
#[derive(Clone)]
pub struct Pixels {
    per_unit: f32,
    per_point: f32,
    ends: Arc<Ends>,
    along: Option<i64>,
    arm: Option<usize>,
}

/// Whether a line this wide, in pixels, is centred on the middle of one: the nearest whole number is odd, 1.5 and 2.5 included, whose
/// middle pixel is then full.
fn on_a_middle(wide: f32) -> bool {
    let from_odd = (wide - 1.0).rem_euclid(2.0);
    wide < 1.0 || from_odd.min(2.0 - from_odd) <= 0.5
}

impl Pixels {
    fn to_pixels(&self, value: i64) -> f32 {
        value as f32 / 100.0 * self.per_unit
    }

    fn of_pixels(&self, at: f32) -> i64 {
        (at / self.per_unit * 100.0).round() as i64
    }

    /// Where the centre of a line of this width goes, in hundredths; the edge of a fill when the width is 0.
    pub fn line(&self, value: i64, width: i64) -> i64 {
        let at = self.to_pixels(value);
        let middle = width > 0 && on_a_middle(self.to_pixels(width));
        // A place worked out a hair under a whole pixel is on it.
        self.of_pixels(if middle { (at + 0.01).floor() + 0.5 } else { (at + 0.01).round() })
    }

    fn fitted(&self, drawing: &Drawing, shapes: &[Shape]) -> Vec<Shape> {
        // The corner that an icon keeps its place from: that of its node, the first shape of its group.
        let corner = shapes.iter().find_map(|shape| match shape {
            Shape::Outline { x, y, paint, .. } | Shape::Rect { x, y, paint, .. } => Some((*x, *y, paint.width)),
            _ => None,
        });
        let mut boxes = Boxes::default();
        let mut fitted = Vec::with_capacity(shapes.len());
        for shape in shapes {
            fitted.push(self.shape(drawing, shape, &boxes, corner));
            if let Shape::Rect { x, y, width, height, paint, .. } = shape
                && *width > SMALL
                && *height > SMALL
            {
                boxes.add(Boxed { across: (*x, *width), down: (*y, *height), stroke: paint.width });
            }
        }
        fitted
    }

    fn shape(&self, drawing: &Drawing, shape: &Shape, boxes: &Boxes, corner: Option<(i64, i64, i64)>) -> Shape {
        let mut fitted = shape.clone();
        match &mut fitted {
            Shape::Wire { points, style } => {
                for (x, y) in points {
                    (*x, *y) = (self.line(*x, style.width), self.line(*y, style.width));
                }
            }
            Shape::Circle { x, y, .. } => (*x, *y) = self.small((*x, *y), boxes),
            Shape::Rect { x, y, width, height, paint, .. } => {
                let centre = (*x + *width / 2, *y + *height / 2);
                let (row, column) = if (*width).max(*height) <= SMALL { self.ends.at(centre, self.arm) } else { (None, None) };
                (*x, *width) = self.side(*x, *width, paint.width, column);
                (*y, *height) = self.side(*y, *height, paint.width, row);
            }
            Shape::Poly { points, closed, paint } => self.polygon(points, *closed, paint.width, boxes),
            Shape::Outline { x, y, outline, paint, .. } => {
                let mut points: Vec<(i64, i64)> = drawing.outlines.get(*outline).into_iter().flatten().map(|&(px, py)| (px + *x, py + *y)).collect();
                self.edges(&mut points, true, paint.width);
                return Shape::Poly { points, closed: true, paint: *paint };
            }
            Shape::Icon { x, y, .. } => {
                // A whole number of pixels from the corner of its node: two calls of one function look the same.
                let (from_x, from_y, width) = corner.unwrap_or((*x, *y, 0));
                let place = |value: i64, from: i64| {
                    let (corner, inside) = (self.to_pixels(from), self.to_pixels(value - from));
                    // The line of the corner goes back to the start of its pixel: what is inside goes the other way, so as to stay in place.
                    self.of_pixels(if width > 0 { (corner + 0.01).floor() + (inside - 0.01).ceil() } else { corner.round() + inside.round() })
                };
                (*x, *y) = (place(*x, from_x), place(*y, from_y));
            }
            // What hides the wire under a name stays inside the line of a box of the same size, which it would cover.
            Shape::Text { ground: Some(ground), .. } => {
                (ground.x, ground.width) = self.inside(ground.x, ground.width);
                (ground.y, ground.height) = self.inside(ground.y, ground.height);
            }
            Shape::Text { .. } => {}
        }
        fitted
    }

    /// A side of a rectangle, from `from`: its two ends on pixels, as far from the line `on` that it is centred on when there is one.
    fn side(&self, from: i64, length: i64, stroke: i64, on: Option<i64>) -> (i64, i64) {
        let Some(width) = on else {
            let (start, end) = (self.line(from, stroke), self.line(from + length, stroke));
            // Never of no width, which epaint does not draw.
            return (start, if length > 0 { (end - start).max(self.of_pixels(1.0)) } else { end - start });
        };
        let centre = self.line(from + length / 2, width);
        let end = self.line(centre + length / 2, stroke).max(centre + self.of_pixels(0.5));
        (2 * centre - end, 2 * (end - centre))
    }

    /// The whole pixels inside the outline of a box that has this side.
    fn inside(&self, from: i64, length: i64) -> (i64, i64) {
        let (line, half) = (style::outline(), self.to_pixels(style::outline()).max(1.0) / 2.0);
        let start = (self.to_pixels(self.line(from, line)) + half - 0.01).ceil();
        let end = (self.to_pixels(self.line(from + length, line)) - half + 0.01).floor();
        (self.of_pixels(start), self.of_pixels((end - start).max(0.0)))
    }

    /// Where the centre of a small shape goes: with the sign of a small square, with the line that ends there, or with the box around it.
    fn small(&self, (x, y): (i64, i64), boxes: &Boxes) -> (i64, i64) {
        if let Some(square) = boxes.square((x, y)) {
            return self.with_a_box((x, y), square);
        }
        let (row, column) = self.ends.at((x, y), self.arm);
        if row.is_none()
            && column.is_none()
            && let Some(around) = boxes.around((x, y))
        {
            return self.with_a_box((x, y), around);
        }
        let otherwise = row.or(column).unwrap_or(style::width_data());
        (self.line(x, column.unwrap_or(otherwise)), self.line(y, row.unwrap_or(otherwise)))
    }

    /// Where `(x, y)` goes with a box around it.
    fn with_a_box(&self, (x, y): (i64, i64), around: &Boxed) -> (i64, i64) {
        let moved = |(from, length): (i64, i64)| {
            let (to, long) = self.side(from, length, around.stroke, None);
            to + long / 2 - from - length / 2
        };
        (x + moved(around.across), y + moved(around.down))
    }

    /// The points of a polygon or of a line: a small one moves as one, another has its straight edges on pixels and its curves between
    /// them follow in proportion.
    fn polygon(&self, points: &mut [(i64, i64)], closed: bool, stroke: i64, boxes: &Boxes) {
        let (min, max) = extent(points);
        let straight_line = is_straight(points);
        if (max.0 - min.0).max(max.1 - min.1) <= SMALL {
            let centre = (min.0.midpoint(max.0), min.1.midpoint(max.1));
            // A straight line goes with the sign of a square that it is a part of, or else by itself.
            let in_a_square = boxes.square(centre).map(|square| self.with_a_box(centre, square));
            let Some(moved) = in_a_square.or_else(|| (!straight_line).then(|| self.small(centre, boxes))) else {
                return self.edges(points, closed, stroke);
            };
            for (x, y) in points {
                (*x, *y) = (*x + moved.0 - centre.0, *y + moved.1 - centre.1);
            }
            return;
        }
        self.edges(points, closed, stroke);
    }

    /// The straight edges of a polygon or of a line on pixels, and its curves in proportion between them.
    fn edges(&self, points: &mut [(i64, i64)], closed: bool, stroke: i64) {
        let Some(&first) = points.first() else { return };
        let (min, max) = extent(points);
        let straight_line = is_straight(points);
        // A fill without a line lies under the outline of its block, which hides its edge.
        let width = self.along.unwrap_or(if closed && stroke == 0 { style::outline() } else { stroke });
        let (mut across, mut down) = (Vec::new(), Vec::new());
        let last = points.last().filter(|_| closed).map(|&last| (last, first));
        for (a, b) in points.iter().copied().zip(points.iter().copied().skip(1)).chain(last) {
            if a.0 == b.0 && (straight_line || (a.1 - b.1).abs() >= STRAIGHT) {
                across.push(a.0);
            } else if a.1 == b.1 && (straight_line || (a.0 - b.0).abs() >= STRAIGHT) {
                down.push(a.1);
            }
        }
        // Ends all aslant stay where they are.
        if across.is_empty() && down.is_empty() {
            return;
        }
        across.extend([min.0, max.0]);
        down.extend([min.1, max.1]);
        let (across, down) = (self.between(across, width), self.between(down, width));
        for (x, y) in points {
            (*x, *y) = (place(&across, *x), place(&down, *y));
        }
    }

    /// Where each of these places goes, in order.
    fn between(&self, mut places: Vec<i64>, width: i64) -> Vec<(i64, i64)> {
        places.sort_unstable();
        places.dedup();
        places.into_iter().map(|at| (at, self.line(at, width))).collect()
    }

    /// The dashes of a line that is on its pixels already, of these lengths and gaps in points: each from the edge of a pixel to that of
    /// another, and never less than one. Too close for a pixel each and a pixel between them, they stay where they are, as evenly spaced.
    pub fn dashes(&self, drawn: &mut [Painted2], dashes: &[f32], gaps: &[f32]) {
        let fits = dashes.iter().zip(gaps).all(|(dash, gap)| gap * self.per_point >= 0.99 && (dash + gap) * self.per_point >= 1.99);
        for dash in drawn {
            let Painted2::LineSegment { points: [a, b], stroke } = dash else { continue };
            // epaint ends a line a pixel past its last point, but one under a pixel wide.
            let past: f32 = if stroke.width * self.per_point <= THIN { 0.0 } else { 0.5 };
            let fit = |from: &mut f32, to: &mut f32| {
                let (start, end) = (*from * self.per_point, *to * self.per_point);
                let (first, last) = (start.min(end), start.max(end));
                let (first, last) = if fits { (first.round(), last.round().max(first.round() + 1.0)) } else { (first, last) };
                // Never of no length, which would have no direction.
                let low = first + past.min((last - first) / 2.0 - 0.005).max(0.0);
                let high = (last - past).max(low + 0.01);
                let (low, high) = (low / self.per_point, high / self.per_point);
                (*from, *to) = if start <= end { (low, high) } else { (high, low) };
            };
            if a.y == b.y {
                fit(&mut a.x, &mut b.x);
            } else if a.x == b.x {
                fit(&mut a.y, &mut b.y);
            }
        }
    }
}

/// Whether these points are one line, across, up or down.
fn is_straight(points: &[(i64, i64)]) -> bool {
    matches!(points, [a, b] if a.0 == b.0 || a.1 == b.1)
}

/// The corners of the box of points.
fn extent(points: &[(i64, i64)]) -> ((i64, i64), (i64, i64)) {
    let first = points.first().copied().unwrap_or_default();
    points.iter().fold((first, first), |(min, max), &(x, y)| ((min.0.min(x), min.1.min(y)), (max.0.max(x), max.1.max(y))))
}

/// Where `at` goes, in proportion between the two of `places` around it.
fn place(places: &[(i64, i64)], at: i64) -> i64 {
    let after = places.partition_point(|&(from, _)| from < at);
    match (after.checked_sub(1).and_then(|before| places.get(before)), places.get(after)) {
        (_, Some(&(from, to))) if from == at => to,
        (Some(&(a, to_a)), Some(&(b, to_b))) => to_a + (at - a) * (to_b - to_a) / (b - a).max(1),
        (Some(&(only, to)), None) | (None, Some(&(only, to))) => at + to - only,
        (None, None) => at,
    }
}
