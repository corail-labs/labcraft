//! A terminal of the frame of the function moved by hand along its edge (notation 2.4, spec 11): dragged, or moved by
//! Ctrl and an arrow (Up, Down), 8 at a time or 64 with Shift; `terminal.move` at the drop, or at the end of a run of
//! presses. It stays on its edge, on the grid of 8, at least a place (24) from the other terminals of its edge, and its
//! order among them can change. Nothing is written while it moves: the canvas shows where it goes.
//!
//! The square of an outer value on the left edge of a structure (`input total.k`) and that of an output on its right edge (`output total.low`)
//! slide in the same way by a drag, under the header and the tabs and above the bottom, with the wires as the drop would draw them
//! ([`labcraft_diagram::preview_slide`]).

use std::collections::HashMap;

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

/// What the drag of the square of a structure shows otherwise.
#[derive(Default)]
pub(crate) struct Slid {
    /// The lowest height and the highest, on the grid.
    range: (i64, i64),
    /// Its height in the drawing shown, from which its preview goes: a new drawing can come during the drag, where it is elsewhere.
    drawn: i64,
    /// The shapes that stand for a group of the drawing meanwhile, by its index, and what is painted of them, for `key`.
    shapes: HashMap<usize, Vec<Shape>>,
    painted: HashMap<usize, Painted>,
    key: Option<Key>,
}

impl Slid {
    /// What stands for the group `index` meanwhile, painted once by `paint` for one height and one `key`; none for a group drawn as it is.
    pub fn painted(&mut self, index: usize, key: Key, paint: impl FnOnce(&[Shape]) -> Painted) -> Option<&Painted> {
        if self.key != Some(key) {
            (self.key, self.painted) = (Some(key), HashMap::new());
        }
        let shapes = self.shapes.get(&index)?;
        Some(self.painted.entry(index).or_insert_with(|| paint(shapes)))
    }
}

/// A terminal of the frame of the function that moves, or the square of a notch or of an output of a structure.
pub(crate) struct Sliding {
    /// Its port, in [`Drawing::ports`]: of a square, the terminal outside.
    pub port: usize,
    /// As `terminal.move` names it: `input x`, `output x`, `input total.k` or `output total.low`.
    pub terminal: String,
    /// For the square of a structure; none for a terminal of the frame of the function.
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
    /// The height it goes to, from the origin, in units.
    pub y: i64,
}

impl Sliding {
    /// The terminal of the frame of the function at `port`, pressed at the height `from`, in units.
    pub fn new(drawing: &Drawing, port: usize, state: State, from: f32) -> Option<Sliding> {
        let found = drawing.ports.get(port)?;
        let terminal = frame_terminal(found)?;
        let origin = drawing.bodies.first()?.origin.1;
        let others = drawing
            .ports
            .iter()
            .enumerate()
            .filter(|&(at, other)| at != port && other.input == found.input && frame_terminal(other).is_some())
            .filter_map(|(_, other)| frame_height(drawing, other))
            .collect();
        let start = frame_height(drawing, found)?;
        // On the edge, the middle of its square; an element parameter has none and is on the edge itself.
        let x = found.square.map_or(found.x as f32 / 100.0, |area| crate::fields::units(area).center().x);
        let origin = origin as f32 / 100.0;
        Some(Sliding { port, terminal, square: None, state, x, origin, from, start, others, y: start })
    }

    /// The square that the terminal `port` stands for ([`wiring::square_at`]), of a notch or of an output, pressed at the height `from`, in
    /// units; else why it stays where it is.
    pub fn square(drawing: &Drawing, port: usize, from: f32) -> Result<Sliding, Said> {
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
        let square = Some(Slid { range, drawn: start, ..Slid::default() });
        Ok(Sliding { port, terminal, square, state: State::Dragging, x, origin, from, start, others, y: start })
    }

    /// The same move over a new drawing, its terminal found again by its name: where it started and where it goes stay,
    /// the other terminals are those of the new drawing. None when the terminal is gone.
    pub fn again(self, drawing: &Drawing) -> Option<Sliding> {
        if self.square.is_some() {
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
            let mut fresh = Sliding { start: self.start, state: self.state, ..Sliding::square(drawing, port, self.from).ok()? };
            fresh.go_to(drawing, self.y);
            return Some(fresh);
        }
        let port = drawing.ports.iter().position(|port| frame_terminal(port).as_deref() == Some(self.terminal.as_str()))?;
        let fresh = Sliding::new(drawing, port, self.state, self.from)?;
        Some(Sliding { start: self.start, y: self.y, ..fresh })
    }

    /// The pointer at the height `at`, in units: the terminal goes to the place nearest it on the grid, free of the
    /// others. A square pressed and not moved stays, off the grid too.
    pub fn set_at(&mut self, drawing: &Drawing, at: f32) {
        let wanted = self.start + (at - self.from).round() as i64;
        if let Some(square) = &self.square {
            let near = (wanted - square.drawn).abs() < GRID as i64 / 2;
            let y = if near { square.drawn } else { nearest_free_within(wanted, square.range, &self.others) };
            self.go_to(drawing, y);
            return;
        }
        let snapped = (wanted as f32 / GRID).round() as i64 * GRID as i64;
        let toward = if wanted >= self.start { 1 } else { -1 };
        self.y = nearest_free(snapped, &self.others, toward);
    }

    /// A square at the height `y`, its preview following.
    fn go_to(&mut self, drawing: &Drawing, y: i64) {
        let Some(square) = self.square.as_mut().filter(|_| y != self.y) else { return };
        self.y = y;
        square.shapes = preview_slide(drawing, self.port, (y - square.drawn) * 100).into_iter().collect();
        square.painted.clear();
    }

    /// One press: by `by` units, to the next free place in that direction.
    pub fn step(&mut self, by: i64) {
        let snapped = ((self.y + by) as f32 / GRID).round() as i64 * GRID as i64;
        self.y = next_free(snapped, &self.others, by.signum());
    }

    /// Whether it goes elsewhere than where it was: for a square, than where the drawing shows it.
    pub fn changed(&self) -> bool {
        self.y != self.square.as_ref().map_or(self.start, |square| square.drawn)
    }

    /// Where it goes on the canvas, in units.
    pub fn at(&self) -> Pos2 {
        Pos2::new(self.x, self.origin + self.y as f32)
    }
}

/// The square that the terminal `port` stands for, as `terminal.move` names it, `input total.k` or `output total.low`; else why no command moves
/// it.
pub(crate) fn square_named(drawing: &Drawing, port: usize) -> Result<String, Said> {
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
        Sliding { port: 0, terminal, square: None, state: State::Dragging, x: 0.0, origin: 0.0, from: 100.0, start, others, y: start }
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
        let mut moving = sliding(40, vec![64]);
        // 48 and 56 are within 24 of 64: the next free one down is 88.
        moving.step(8);
        assert_eq!(moving.y, 88);
        moving.step(-8);
        assert_eq!(moving.y, 40);
        moving.step(-64);
        assert_eq!(moving.y, -24);
    }
}
