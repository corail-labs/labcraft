//! A terminal of the frame of the function moved by hand along its edge (notation 2.4, spec 11): dragged, or moved by
//! Ctrl and an arrow (Up, Down), 8 at a time or 64 with Shift; `terminal.move` at the drop, or at the end of a run of
//! presses. It stays on its edge, on the grid of 8, at least a place (24) from the other terminals of its edge, and its
//! order among them can change. Nothing is written while it moves: the canvas shows its square where it goes, with its wires as the drop would
//! draw them ([`labcraft_diagram::preview_slide`]).
//!
//! The square of an outer value on the left edge of a structure (`input total.k`) and that of an output on its right edge (`output total.low`)
//! slide in the same way by a drag, under the header and the tabs and above the bottom.

use std::collections::{HashMap, HashSet};

use egui::Pos2;
use kit_i18n::{Said, says};
use labcraft_diagram::{Drawing, Port, Shape, beside_a_notch, preview_slide, right_edge, stays_on_the_bottom_line, takes_heights};

use crate::moving::GRID;
use crate::paint::{Key, Painted};
use crate::signature::{frame_height, frame_terminal};
use crate::{entering, parts, wiring};

/// The room between two terminals of one edge, in units (notation 2.1).
pub(crate) const PLACE: i64 = 24;
/// How far a terminal can be looked for a free place, in steps of the grid: past it, it stays where the pointer is.
const SEARCH: i64 = 4096;

/// How the move goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum State {
    Dragging,
    /// A run of presses of Ctrl and an arrow, the last at `last`, in seconds: one move (notation 2.6).
    Keys {
        last: f64,
    },
    /// Asked of the host: the terminal shows where it went until the new drawing comes, or the host says it failed.
    Asked,
}

/// What is drawn otherwise while a square slides: a group of the drawing or the mark of a diagnostic, by its index.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Part {
    Group(usize),
    Mark(usize),
}

/// What the canvas shows otherwise while a square slides.
#[derive(Default)]
pub(crate) struct Slid {
    /// The shapes that stand for a part of the drawing meanwhile, and what is painted of them, for `key`. Of a mark, those that stay: a wire
    /// that moves is not in red, and is when the drop has drawn it.
    shapes: HashMap<Part, Vec<Shape>>,
    painted: HashMap<Part, Painted>,
    key: Option<Key>,
}

impl Slid {
    /// What stands for `part` meanwhile, painted once by `paint` for one height and one `key`; none for what is drawn as it is.
    pub fn painted(&mut self, part: Part, key: Key, paint: impl FnOnce(&[Shape]) -> Painted) -> Option<&Painted> {
        if self.key != Some(key) {
            (self.key, self.painted) = (Some(key), HashMap::new());
        }
        let shapes = self.shapes.get(&part)?;
        Some(self.painted.entry(part).or_insert_with(|| paint(shapes)))
    }

    /// Whether other shapes stand for `part` meanwhile.
    pub fn stands_for(&self, part: Part) -> bool {
        self.shapes.contains_key(&part)
    }
}

/// A terminal of the frame of the function that moves, or the square of a notch or of an output of a structure.
pub(crate) struct Sliding {
    /// Its port, in [`Drawing::ports`]: of a square, the terminal outside.
    pub port: usize,
    /// As `terminal.move` names it: `input x`, `output x`, `input total.k` or `output total.low`.
    pub terminal: String,
    /// What its square draws otherwise; none for an element parameter, which has no square.
    pub square: Option<Slid>,
    pub state: State,
    /// Where it is on the canvas across, and the height of the origin of the frame (spec 11), in units.
    x: f32,
    origin: f32,
    /// Where the press was, in units, for a drag.
    from: f32,
    /// Its height when the move started, and those of the other terminals of its edge, from the origin, in units.
    start: i64,
    others: Vec<i64>,
    /// The lowest height and the highest on the edge of a structure, on the grid; none on that of the function, whose frame grows.
    range: Option<(i64, i64)>,
    /// Its height in the drawing shown, from which its preview goes: a new drawing can come during the drag, where it is elsewhere.
    drawn: i64,
    /// The height it goes to, from the origin, in units.
    pub y: i64,
}

impl Sliding {
    /// The terminal of the frame of the function at `port`, pressed at the height `from`, in units.
    pub fn new(drawing: &Drawing, port: usize, state: State, from: f32) -> Option<Sliding> {
        let found = drawing.ports.get(port)?;
        let terminal = frame_terminal(found)?;
        let origin = drawing.bodies.first()?.origin.1;
        let others = heights_on_the_function(drawing, !found.input, Some(port));
        let start = frame_height(drawing, found)?;
        // On the edge, the middle of its square; an element parameter has none and is on the edge itself.
        let x = found.square.map_or(found.x as f32 / 100.0, |area| crate::fields::units(area).center().x);
        let origin = origin as f32 / 100.0;
        let square = found.square.map(|_| Slid::default());
        Some(Sliding { port, terminal, square, state, x, origin, from, start, others, range: None, drawn: start, y: start })
    }

    /// The square that the terminal `port` stands for ([`wiring::square_at`]), of the function, of a notch or of an output, pressed at the height
    /// `from`, in units; else why it stays where it is.
    pub fn square(drawing: &Drawing, port: usize, from: f32) -> Result<Sliding, Said> {
        if let Some(sliding) = Sliding::new(drawing, port, State::Dragging, from) {
            return Ok(sliding);
        }
        let terminal = square_named(drawing, port)?;
        let stays = || says!("This square stays where it is");
        let output = parts::output_outside(drawing, port);
        let port = output.unwrap_or(port);
        let found = drawing.ports.get(port).ok_or_else(stays)?;
        let (placed, node) = found.placed.and_then(|placed| Some((placed, drawing.placed.get(placed)?))).ok_or_else(stays)?;
        let beside = if output.is_some() { right_edge(drawing, placed, output) } else { beside_a_notch(drawing, port) };
        let ((edge, top, bottom), taken) = beside.ok_or_else(stays)?;
        let origin = node.corner().1;
        let (range, others) = entering::room((top, bottom), &taken, origin);
        let start = crate::rerouting::unit(found.y - origin);
        let (x, origin) = (edge as f32 / 100.0, origin as f32 / 100.0);
        let (square, range) = (Some(Slid::default()), Some(range));
        Ok(Sliding { port, terminal, square, state: State::Dragging, x, origin, from, start, others, range, drawn: start, y: start })
    }

    /// The same move over a new drawing, its terminal found again by its name: where it started and where it goes stay,
    /// the other terminals are those of the new drawing. None when the terminal is gone.
    pub fn again(self, drawing: &Drawing) -> Option<Sliding> {
        let mut fresh = if self.range.is_some() {
            // Those of its structure and of its value first: what names a square reads every port.
            let (_, named_as) = self.terminal.split_once(' ')?;
            let (structure, value) = named_as.rsplit_once('.')?;
            let of_it = |port: &Port| {
                let node = port.placed.filter(|_| !port.frame).and_then(|placed| drawing.placed.get(placed));
                let is_its = node.is_some_and(|node| [&node.label, &node.name].into_iter().any(|name| name == structure));
                is_its && if port.input { value_that_enters(port) } else { &port.value } == value
            };
            let named = |port: usize| square_named(drawing, port).is_ok_and(|terminal| terminal == self.terminal);
            let mut squares = drawing.ports.iter().enumerate().filter(|(_, port)| of_it(port));
            let port = squares.find_map(|(at, _)| named(at).then_some(at))?;
            Sliding::square(drawing, port, self.from).ok()?
        } else {
            let port = drawing.ports.iter().position(|port| frame_terminal(port).as_deref() == Some(self.terminal.as_str()))?;
            Sliding::new(drawing, port, self.state, self.from)?
        };
        (fresh.start, fresh.state) = (self.start, self.state);
        fresh.go_to(drawing, self.y);
        Some(fresh)
    }

    /// The pointer at the height `at`, in units: the terminal goes to the place nearest it on the grid, free of the
    /// others. One pressed and not moved stays, off the grid too.
    pub fn set_at(&mut self, drawing: &Drawing, at: f32) {
        let wanted = self.start + (at - self.from).round() as i64;
        let y = if (wanted - self.drawn).abs() < GRID as i64 / 2 {
            self.drawn
        } else if let Some(range) = self.range {
            nearest_free_within(wanted, range, &self.others)
        } else {
            let snapped = (wanted as f32 / GRID).round() as i64 * GRID as i64;
            nearest_free(snapped, &self.others, if wanted >= self.start { 1 } else { -1 })
        };
        self.go_to(drawing, y);
    }

    /// At the height `y`, the preview of its square following.
    fn go_to(&mut self, drawing: &Drawing, y: i64) {
        if y == self.y {
            return;
        }
        self.y = y;
        if let Some(square) = &mut self.square {
            let groups = preview_slide(drawing, self.port, (y - self.drawn) * 100);
            let marks = marks_that_stay(drawing, &groups);
            let groups = groups.into_iter().map(|(index, shapes)| (Part::Group(index), shapes));
            square.shapes = groups.chain(marks.into_iter().map(|(index, shapes)| (Part::Mark(index), shapes))).collect();
            square.painted.clear();
        }
    }

    /// One press: by `by` units, to the next free place in that direction.
    pub fn step(&mut self, drawing: &Drawing, by: i64) {
        let snapped = ((self.y + by) as f32 / GRID).round() as i64 * GRID as i64;
        self.go_to(drawing, next_free(snapped, &self.others, by.signum()));
    }

    /// Whether it goes elsewhere than where the drawing shows it.
    pub fn changed(&self) -> bool {
        self.y != self.drawn
    }

    /// Its port, when it has a square, which the canvas draws where it goes.
    pub fn square_port(&self) -> Option<usize> {
        self.square.as_ref().map(|_| self.port)
    }

    /// How far it goes from where the drawing shows it, in units.
    pub fn by(&self) -> f32 {
        (self.y - self.drawn) as f32
    }

    /// Where it goes on the canvas, in units.
    pub fn at(&self) -> Pos2 {
        Pos2::new(self.x, self.origin + self.y as f32)
    }
}

/// The heights of the inputs of the function, or of its outputs, but that of the port `but`, from the origin of its frame, in units.
fn heights_on_the_function(drawing: &Drawing, inputs: bool, but: Option<usize>) -> Vec<i64> {
    // An input of the function gives a value, so its port is no input.
    let of_the_edge = |port: &Port| port.input != inputs && frame_terminal(port).is_some();
    let others = drawing.ports.iter().enumerate().filter(|&(at, port)| Some(at) != but && of_the_edge(port));
    others.filter_map(|(_, port)| frame_height(drawing, port)).collect()
}

/// The height that an input of the function, or an output, made by a drop at the height `at`, in units, takes on its edge, from the origin of the
/// frame: the free place on the grid nearest there, with the room that a slide keeps between two terminals.
pub(crate) fn height_on_the_function(drawing: &Drawing, input: bool, at: f32) -> Option<i64> {
    let origin = drawing.bodies.first()?.origin.1 as f32 / 100.0;
    let wanted = (at - origin).round() as i64;
    let (grid, far) = (GRID as i64, SEARCH * GRID as i64);
    let low = wanted.div_euclid(grid) * grid - far;
    // No bound on this edge: the frame grows.
    Some(nearest_free_within(wanted, (low, low + 2 * far), &heights_on_the_function(drawing, input, None)))
}

/// The marks of diagnostics that draw again a wire, or a name over it, that `groups` draw elsewhere, by their index, with the shapes of each that
/// stay. `groups`: the shapes that stand for each group of the drawing ([`preview_slide`]).
fn marks_that_stay(drawing: &Drawing, groups: &[(usize, Vec<Shape>)]) -> Vec<(usize, Vec<Shape>)> {
    if drawing.marks.is_empty() {
        return Vec::new();
    }
    fn route(shape: &Shape) -> Option<&[(i64, i64)]> {
        match shape {
            Shape::Wire { points, .. } => Some(points),
            _ => None,
        }
    }
    let (mut routes, mut others) = (HashSet::new(), Vec::new());
    for (index, now) in groups {
        let Some(was) = drawing.groups.get(*index) else { continue };
        let kept: HashSet<&[(i64, i64)]> = now.iter().filter_map(route).collect();
        // A mark draws the path of one reader, or an open wire as it is.
        let readers = was.wire.iter().flat_map(|wire| wire.readers.iter().map(|(_, points)| points.as_slice()));
        routes.extend(was.shapes.iter().filter_map(route).chain(readers).filter(|points| !kept.contains(points)));
        if was.wire.as_ref().is_none_or(|wire| wire.open.is_some()) {
            others.extend(was.shapes.iter().filter(|shape| route(shape).is_none() && !now.contains(shape)));
        }
    }
    let moves = |shape: &Shape| route(shape).map_or_else(|| others.contains(&shape), |points| routes.contains(points));
    let marks = drawing.marks.iter().enumerate().filter(|(_, mark)| mark.shapes.iter().any(moves));
    marks.map(|(index, mark)| (index, mark.shapes.iter().filter(|shape| !moves(shape)).cloned().collect())).collect()
}

/// The square that the terminal `port` stands for, as `terminal.move` names it, `input x` or `output y` of the function, `input total.k` or
/// `output total.low` of a structure; else why no command moves it.
pub(crate) fn square_named(drawing: &Drawing, port: usize) -> Result<String, Said> {
    if let Some(terminal) = drawing.ports.get(port).and_then(frame_terminal) {
        return Ok(terminal);
    }
    let stays =
        |what: Said| says!("Only the square of an outer value or of an output slides along its edge: {what} stays where the placement puts it", what);
    let found = drawing.ports.get(port).ok_or_else(|| stays(says!("this one")))?;
    let node = found.placed.and_then(|placed| drawing.placed.get(placed)).ok_or_else(|| stays(says!("this one")))?;
    let output = parts::output_outside(drawing, port);
    if output.is_none() && !wiring::is_notch(drawing, found) {
        return Err(stays(parts::square_kind(drawing, port).unwrap_or_else(|| says!("this one"))));
    }
    if output.is_some_and(|output| stays_on_the_bottom_line(drawing, output)) {
        return Err(says!("The error stays on the bottom line"));
    }
    // As `layout` names it: by its label first (spec 11).
    let structure = if node.label.is_empty() { &node.name } else { &node.label };
    if structure.is_empty() {
        return Err(parts::no_command_names_it());
    }
    if !takes_heights(drawing, node) {
        return Err(says!("The height of this square holds with the arms in tabs"));
    }
    match output.and_then(|output| drawing.ports.get(output)) {
        Some(output) if output.value.is_empty() => Err(parts::no_name()),
        Some(output) => Ok(format!("output {structure}.{}", output.value)),
        None => Ok(format!("input {structure}.{}", value_that_enters(found))),
    }
}

/// The value that enters by the notch `port`, by the name of its entry: `s` for a notch that shows the field `s.low`.
fn value_that_enters(port: &Port) -> &str {
    port.enters_as().split('.').next().unwrap_or_default()
}

fn is_free(y: i64, others: &[i64]) -> bool {
    others.iter().all(|other| (y - other).abs() >= PLACE)
}

/// The free place on the grid nearest `y`, the one `toward` first when two are as near.
fn nearest_free(y: i64, others: &[i64], toward: i64) -> i64 {
    let step = GRID as i64;
    for k in 0..=SEARCH {
        for side in [toward, -toward] {
            let candidate = y + side * k * step;
            if is_free(candidate, others) {
                return candidate;
            }
        }
    }
    y
}

/// The free place on the grid nearest `y` from `low` to `high`, both on the grid; the first one under `high` when none is free there.
pub(crate) fn nearest_free_within(y: i64, (low, high): (i64, i64), others: &[i64]) -> i64 {
    let step = GRID as i64;
    // The two nearest places not tried yet, one on each side of `y`: the frame can hold a great many.
    let mut above = low + (y.clamp(low, high) - low).div_euclid(step) * step;
    let mut below = above + step;
    while above >= low || below <= high {
        let up = above >= low && (below > high || y - above <= below - y);
        let place = if up { above } else { below };
        if is_free(place, others) {
            return place;
        }
        if up {
            above -= step;
        } else {
            below += step;
        }
    }
    next_free(high, others, 1)
}

/// The first free place on the grid from `y` on, in the direction `toward`.
fn next_free(y: i64, others: &[i64], toward: i64) -> i64 {
    let step = GRID as i64 * if toward < 0 { -1 } else { 1 };
    (0..=SEARCH).map(|k| y + k * step).find(|&candidate| is_free(candidate, others)).unwrap_or(y)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sliding(start: i64, others: Vec<i64>) -> Sliding {
        let terminal = "input a".to_owned();
        let (x, origin, range) = (0.0, 0.0, None);
        Sliding { port: 0, terminal, square: None, state: State::Dragging, x, origin, from: 100.0, start, others, range, drawn: start, y: start }
    }

    /// Notation 2.4, by hand: on the grid of 8, at least 24 from another terminal of its edge, its order free to change.
    #[test]
    fn a_dragged_terminal_goes_on_the_grid_and_keeps_its_room() {
        let (mut moving, drawing) = (sliding(40, vec![88, 136]), Drawing::default());
        // 13 down from 40 is 53, on the grid 56.
        moving.set_at(&drawing, 113.0);
        assert_eq!(moving.y, 56);
        // 100 is 104 on the grid, within 24 of 88: the nearest free place, going down first, is 112, 24 from both.
        moving.set_at(&drawing, 160.0);
        assert_eq!(moving.y, 112);
        // Past the last one.
        moving.set_at(&drawing, 300.0);
        assert_eq!(moving.y, 240);
        moving.set_at(&drawing, 100.0);
        assert!(!moving.changed());
    }

    /// Off the grid, one moved by less than half a step stays; past it, it goes to the grid, 43 + 5 on 48.
    #[test]
    fn a_terminal_off_the_grid_pressed_in_place_stays() {
        let (mut moving, drawing) = (sliding(43, vec![]), Drawing::default());
        for (at, y) in [(100.0, 43), (103.0, 43), (97.0, 43), (105.0, 48), (100.0, 43)] {
            moving.set_at(&drawing, at);
            assert_eq!((moving.y, moving.changed()), (y, y != 43), "at {at}");
        }
    }

    /// By hand: half way between two places, the higher one; none free within, the first one under.
    #[test]
    fn a_place_is_found_within_an_edge() {
        assert_eq!(nearest_free_within(53, (40, 120), &[]), 56);
        assert_eq!(nearest_free_within(10, (40, 120), &[]), 40);
        assert_eq!(nearest_free_within(300, (40, 120), &[]), 120);
        assert_eq!(nearest_free_within(80, (40, 120), &[80]), 56);
        assert_eq!(nearest_free_within(80, (72, 88), &[80]), 104);
    }

    #[test]
    fn a_press_goes_to_the_next_free_place_in_its_direction() {
        let (mut moving, drawing) = (sliding(40, vec![64]), Drawing::default());
        // 48 and 56 are within 24 of 64: the next free one down is 88.
        moving.step(&drawing, 8);
        assert_eq!(moving.y, 88);
        moving.step(&drawing, -8);
        assert_eq!(moving.y, 40);
        moving.step(&drawing, -64);
        assert_eq!(moving.y, -24);
    }
}
