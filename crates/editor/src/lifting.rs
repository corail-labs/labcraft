//! A constant dragged by its box or by its corner (notation 2.7, "Moving" and "Size"): the box of a constant written on a
//! terminal goes off it and makes a named constant where it is dropped, and the corner of a text or an array enlarges it.
//! Nothing is written while the pointer moves: the canvas shows the box where the drop puts it.

use egui::{Pos2, Rect, Vec2};
use labcraft_diagram::{Drawing, Holds, NODE_HEIGHT, below_corner};

use crate::Gesture;
use crate::fields::{takes_constant, units};
use crate::frames::{InFrame, in_frame_of, snapped};
use crate::moving::GRID;
use crate::sizing::State;
use crate::wiring::{hundredths, unit};

/// How near the corner of a box a press takes it, in units, outside it.
const CORNER: f32 = 3.0;
/// How far into the box from its corner a press takes it, in units: the three strokes that the editor draws there reach
/// 13 units along its diagonal (`paint_corner`), and a press on them takes the corner.
const GRIP: f32 = 14.0;
/// How far from the corner or the dot of a constant a press takes it, on the screen, in points: a reach that a small zoom
/// does not shrink.
pub(crate) const REACH: f32 = 4.0;
/// The most that reach is for the dot, in units, whatever the zoom: it stays off the node and its other terminals.
const MOST_REACH: f32 = 6.0;
/// The dot that the pointer makes appear right of the box of a constant written on a terminal (notation 2.7, "A wire to a
/// second input"): how far right of the box its centre is, and its radius, in units.
const DOT_GAP: f32 = 3.0;
pub(crate) const DOT: f32 = 2.0;

/// What the drag holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// The box of the constant of the input `port`, by its index in [`Drawing::ports`], taken off its terminal.
    Lift { port: usize },
    /// The corner of a text or an array written on the input `port`.
    Inline { port: usize },
    /// The corner of the named constant `placed`, a text or an array, by its index in [`Drawing::placed`].
    Named { placed: usize },
}

/// What a press near a constant takes, before what it is on (notation 2.7): a corner, which enlarges its box, or the dot
/// right of a box written on a terminal, where a wire to a second input starts, with its input by its index in
/// [`Drawing::ports`]. Each with the box, in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Handle {
    Corner(Held, Rect),
    Dot(usize, Rect),
}

/// Where the drop of a box taken off its terminal puts it, judged for the frame under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Landing {
    /// The frame, as a command names it; none where the drop is refused.
    pub frame: Option<InFrame>,
    /// The corner of the named constant in that frame, in units from its origin: `at` of `constant.add`.
    pub at: (i64, i64),
    /// Its box there, in units of the canvas.
    pub area: Rect,
    /// Why the drop writes nothing there, when it does not.
    pub refused: Option<&'static str>,
}

/// A constant dragged, or asked of the host and not drawn yet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Lifting {
    pub held: Held,
    /// Its box where the drawing has it, in units.
    pub area: Rect,
    /// Where the press was, and where the pointer is, in units.
    pub from: Pos2,
    pub at: Pos2,
    pub state: State,
    /// For a box taken off its terminal: where the drop puts it, once it is far enough from its place.
    pub landing: Option<Landing>,
}

/// The box of the constant written on `port`, in units, when a gesture takes it: an input of a node that holds a constant
/// that a field can write again (notation 2.6).
fn inline_box(drawing: &Drawing, port: usize) -> Option<Rect> {
    let found = drawing.ports.get(port)?;
    let held = matches!(found.holds, Holds::Constant(_)) && !found.literal.is_empty() && takes_constant(drawing, found);
    found.constant.filter(|_| held).map(units)
}

/// The dot right of the box of `area`, where a wire to a second input starts, in units.
pub(crate) fn dot_of(area: Rect) -> Pos2 {
    Pos2::new(area.max.x + DOT_GAP, area.center().y)
}

/// The corner or the dot of a constant under `unit` (notation 2.7), as a press takes them: a corner first, then a dot.
/// `reach` is how far from them a press takes them, in units: no more than a third of the height of the box for a corner,
/// never inside the box for a dot, so that a small zoom leaves the box to its drag. `shown` says whether a node shows.
pub(crate) fn handle_under(
    drawing: &Drawing,
    unit: Pos2,
    reach: f32,
    visible: &dyn Fn(Option<usize>) -> bool,
    shown: &dyn Fn(usize) -> bool,
) -> Option<Handle> {
    // Just outside the box, or on the strokes drawn in its corner, no further than half its height into it; on all of
    // them over the scroll bar of an array, which would take them otherwise (notation 2.7, "Size").
    let near_corner_grip = |area: Rect, grip: f32| {
        let (inside, outside) = (area.max - unit, reach.max(CORNER));
        inside.min_elem() >= -outside && inside.x.max(0.0) + inside.y.max(0.0) <= grip.max(outside)
    };
    let near_corner = |area: Rect| near_corner_grip(area, GRIP.min(area.height() / 2.0));
    // Nor nearer its terminal than the dot, which a small zoom would let the dot take.
    let near_dot = |area: Rect, port: &labcraft_diagram::Port| {
        let dot = dot_of(area).distance(unit);
        dot <= reach.clamp(DOT + 1.0, MOST_REACH) && !area.contains(unit) && dot < crate::wiring::centre(port).distance(unit)
    };
    // The cheap test of where the box is first, then what the input takes.
    let inline = |port: usize, near: &dyn Fn(Rect, &labcraft_diagram::Port) -> bool| {
        let found = drawing.ports.get(port)?;
        found.constant.map(units).filter(|&area| near(area, found))?;
        inline_box(drawing, port).filter(|_| visible(found.within))
    };
    let near_corner_of = |area: Rect, _: &labcraft_diagram::Port| near_corner(area);
    let corner = (0..drawing.ports.len())
        .filter(|&port| drawing.ports.get(port).is_some_and(|found| found.enlarges))
        .find_map(|port| inline(port, &near_corner_of).map(|area| Handle::Corner(Held::Inline { port }, area)))
        .or_else(|| {
            drawing.placed.iter().enumerate().find_map(|(placed, found)| {
                let near = |area: Rect| if crate::arrays::scroll_of(found).is_some() { near_corner_grip(area, GRIP) } else { near_corner(area) };
                let area = found.constant.map(units).filter(|&area| found.box_size.is_some() && near(area))?;
                (!found.name.is_empty() && shown(placed)).then_some(Handle::Corner(Held::Named { placed }, area))
            })
        });
    // The nearest dot, of the few that reach it.
    corner.or_else(|| {
        (0..drawing.ports.len())
            .filter_map(|port| inline(port, &near_dot).map(|area| (port, area)))
            .min_by(|a, b| dot_of(a.1).distance(unit).total_cmp(&dot_of(b.1).distance(unit)))
            .map(|(port, area)| Handle::Dot(port, area))
    })
}

/// Why the text of a call under `unit` stays where it is (notation 2.7, "What stays in its place"): the template of a
/// `string.format` or an error category, which no wire could bring, are neither moved nor enlarged. None elsewhere.
pub(crate) fn stays_under(
    drawing: &Drawing,
    unit: Pos2,
    visible: &dyn Fn(Option<usize>) -> bool,
    shown: &dyn Fn(usize) -> bool,
) -> Option<&'static str> {
    let template = drawing.ports.iter().any(|port| {
        !port.never.is_empty()
            && matches!(port.holds, Holds::Constant(_))
            && port.placed.is_some()
            && visible(port.within)
            && port.constant.is_some_and(|area| units(area).contains(unit))
    });
    let category = || {
        drawing
            .placed
            .iter()
            .enumerate()
            .any(|(placed, found)| found.category.as_ref().is_some_and(|category| units(category.area).contains(unit)) && shown(placed))
    };
    if template {
        Some("The template of a string.format is text of the call: it stays on its node")
    } else if category() {
        Some("An error category is text of the call: it stays on its node")
    } else {
        None
    }
}

/// The enlarged array, a named constant shown, whose `+` (notation 2.7, "Size") is under `unit`: its node, by its index in
/// [`Drawing::placed`], and the `+` in units.
pub(crate) fn plus_under(drawing: &Drawing, unit: Pos2, shown: &dyn Fn(usize) -> bool) -> Option<(usize, Rect)> {
    drawing.placed.iter().enumerate().find_map(|(placed, found)| {
        let plus = found.array.as_ref().map(|array| units(array.plus)).filter(|plus| plus.contains(unit))?;
        (!found.name.is_empty() && shown(placed)).then_some((placed, plus))
    })
}

impl Lifting {
    /// The box of the constant written on the input `port`, pressed at `from`, to take it off its terminal; none for an input
    /// that holds none that a gesture takes.
    pub fn lift(drawing: &Drawing, port: usize, from: Pos2) -> Option<Lifting> {
        let area = inline_box(drawing, port)?;
        Some(Lifting { held: Held::Lift { port }, area, from, at: from, state: State::Dragging, landing: None })
    }

    /// The corner `held` of the box `area`, pressed at `from`.
    pub fn corner(held: Held, area: Rect, from: Pos2) -> Lifting {
        Lifting { held, area, from, at: from, state: State::Dragging, landing: None }
    }

    /// The gesture it is, for the lock of the host (architecture 12.5): none once asked.
    pub fn gesture(&self) -> Option<Gesture> {
        match self.held {
            _ if self.state != State::Dragging => None,
            Held::Lift { .. } => Some(Gesture::Move),
            Held::Inline { .. } | Held::Named { .. } => Some(Gesture::Resize),
        }
    }

    /// How far the pointer moved the box, in units.
    fn moved(&self) -> Vec2 {
        self.at - self.from
    }

    /// The pointer at `at`, over the frame `body` (the deepest under it): where the drop of a box taken off its terminal
    /// puts it, or nothing while it stays within a step of its place (notation 2.7, "Moving").
    pub fn set_at(&mut self, drawing: &Drawing, at: Pos2, body: usize) {
        self.at = at;
        let Held::Lift { port } = self.held else { return };
        let moved = self.moved();
        if moved.x.abs() < GRID && moved.y.abs() < GRID {
            self.landing = None;
            return;
        }
        let Some(input) = drawing.ports.get(port) else { return };
        // The box stands below the corner of the named constant as the drawing places it; the corner goes on the grid.
        let below = below_corner(hundredths(self.area.size().to_pos2()).1);
        let corner = self.area.min + moved - unit((0, below)).to_vec2();
        let at = snapped(drawing, body, corner);
        let origin = drawing.bodies.get(body).map_or((0, 0), |found| found.origin);
        let min = unit((origin.0 + at.0 * 100, origin.1 + at.1 * 100 + below));
        // A frame that sees the input: its own, or one around it (decision of the owner, 2026-12-17).
        let frame = in_frame_of(drawing, body);
        let refused = if !drawing.body_within(input.body, body) {
            Some("A constant goes in the frame of its node or in one around it, where its input sees it")
        } else if frame.is_none() {
            Some("No command names this frame: drop the constant in another one")
        } else {
            None
        };
        self.landing = Some(Landing { frame, at, area: Rect::from_min_size(min, self.area.size()), refused });
    }

    /// The size the corner gives, in units: from the box, by steps of the grid, one line at least (notation 2.7, "Size").
    pub fn size(&self) -> (i64, i64) {
        let least = NODE_HEIGHT / 100;
        let grown = self.area.size() + self.moved();
        let step = |value: f32| (((value / GRID).round() * GRID) as i64).max(least);
        (step(grown.x), step(grown.y))
    }

    /// The box as the corner leaves it, in units.
    pub fn enlarged(&self) -> Rect {
        let (width, height) = self.size();
        Rect::from_min_size(self.area.min, Vec2::new(width as f32, height as f32))
    }

    /// Whether the corner changes the size of the box: that of its entry for a named constant, the box drawn otherwise. A
    /// corner let go within half a step of where it was pressed changes nothing, whatever the grid makes of a box that is
    /// not on it.
    fn resized(&self, drawing: &Drawing) -> bool {
        let moved = self.moved();
        if moved.x.abs() < GRID / 2.0 && moved.y.abs() < GRID / 2.0 {
            return false;
        }
        let named = match self.held {
            Held::Named { placed } => drawing.placed.get(placed).and_then(|found| found.box_size),
            _ => None,
        };
        let (width, height) = self.size();
        (width * 100, height * 100) != named.unwrap_or_else(|| hundredths(self.area.size().to_pos2()))
    }

    /// What the drop asks for: a box taken off its terminal, a named constant where it lands, wired to its input; a corner,
    /// the size it gives. None when nothing changes; the reason of a refusal, which the status bar says.
    pub fn intent(&self, drawing: &Drawing) -> Result<Option<crate::Intent>, String> {
        match self.held {
            Held::Lift { port } => {
                let Some(landing) = &self.landing else { return Ok(None) };
                if let Some(refused) = landing.refused {
                    return Err(refused.to_owned());
                }
                let (Some(input), Some(within)) = (drawing.ports.get(port), landing.frame.clone()) else { return Ok(None) };
                Ok(Some(named(drawing, input, landing.at, within, None)))
            }
            _ if !self.resized(drawing) => Ok(None),
            Held::Named { placed } => {
                let constant = drawing.placed.get(placed).map(|found| found.name.clone()).unwrap_or_default();
                Ok(Some(crate::Intent::ResizeConstant { constant, size: self.size() }))
            }
            Held::Inline { port } => {
                // Enlarged where it stands, its box from the corner of the named constant (2.7, "Size").
                let Some(input) = drawing.ports.get(port) else { return Ok(None) };
                let Some(within) = in_frame_of(drawing, input.body) else { return Ok(None) };
                let at = snapped(drawing, input.body, self.area.min);
                Ok(Some(named(drawing, input, at, within, Some(self.size()))))
            }
        }
    }
}

/// The named constant that the constant of `input` becomes at `at` in the frame `within`, of `size` when its corner made it
/// (notation 2.7): named after that input, or `constant` when that says nothing (N-14, numbered when taken).
fn named(drawing: &Drawing, input: &labcraft_diagram::Port, at: (i64, i64), within: InFrame, size: Option<(i64, i64)>) -> crate::Intent {
    let name = crate::signature::fresh(crate::signature::constant_base(&input.caption), &crate::signature::names_taken(drawing));
    crate::Intent::NamedConstant {
        value: input.literal.clone(),
        name,
        at,
        within,
        first: (input.name.clone(), (!input.arm.is_empty()).then(|| input.arm.clone())),
        second: None,
        size,
        replace: false,
        accept_mismatch: false,
    }
}
