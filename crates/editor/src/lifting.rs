//! A constant dragged by its box or by its corner (notation 2.7, "Moving" and "Size"): the box of a constant written on a
//! terminal goes off it and makes a named constant where it is dropped, the corner of a text or an array enlarges it, and
//! its left edge makes it wider or narrower.
//! Nothing is written while the pointer moves: the canvas shows the box where the drop puts it.
//! "Detach the constant" and "Attach to its input", in the context menu, move a constant without a drag (notation 2.6).

use egui::{Pos2, Rect, Vec2};
use kit_i18n::{Said, says};
use labcraft_diagram::{Drawing, Holds, NODE_HEIGHT, Placed, Port, below_corner};

use crate::Gesture;
use crate::fields::{arm_of, cut_constant_why, lifts_constant, takes_constant, units};
use crate::frames::{InFrame, in_frame_of, snapped};
use crate::moving::GRID;
use crate::rerouting;
use crate::sizing::State;
use crate::wiring::{hundredths, readers_of, unit};

/// How near the corner of a box a press takes it, in units, outside it.
const CORNER: f32 = 3.0;
/// The strokes drawn in a corner that enlarges what it ends, how far each goes from it along an edge, in units, and how far
/// inside the edges they stay. A press on any of them takes the corner, so that what is drawn is what is taken.
const STROKES: &[f32] = &[3.0, 6.0, 9.0];
/// Those of a box of one line, where the third would cover its last character.
const STROKES_OF_A_LINE: &[f32] = &[3.0, 6.0];
pub(crate) const INSET: f32 = 2.0;
/// Under this height a box holds one line, in units: its lines are 16 high (notation 2.7, "Size").
const ONE_LINE: f32 = 24.0;
/// How far into a box its left edge is taken, in units, but no more than a quarter of it, and how far outside.
pub(crate) const EDGE: f32 = 4.0;
const OUTSIDE: f32 = 2.0;
/// How far from the corner or the dot of a constant a press takes it, on the screen, in points: a reach that a small zoom
/// does not shrink.
pub(crate) const REACH: f32 = 4.0;
/// The most that reach is for the dot, in units, whatever the zoom: it stays off the node and its other terminals.
const MOST_REACH: f32 = 6.0;
/// The dot that the pointer makes appear right of the box of a constant written on a terminal (notation 2.7, "A wire to a
/// second input"): how far right of the box its centre is, and its radius, in units.
const DOT_GAP: f32 = 3.0;
pub(crate) const DOT: f32 = 2.0;

/// The strokes of the corner of a box of `height`, in units.
pub(crate) fn strokes(height: f32) -> &'static [f32] {
    if height < ONE_LINE { STROKES_OF_A_LINE } else { STROKES }
}

/// What of a box a drag pulls to give it another size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Pull {
    /// Its bottom right corner: its width and its height, its top left corner staying.
    Corner,
    /// Its left edge: its width, its right edge staying, where its wire leaves it.
    Left,
}

impl Pull {
    /// The pointer over it, or while it is dragged.
    pub fn cursor(self) -> egui::CursorIcon {
        match self {
            Pull::Corner => egui::CursorIcon::ResizeNwSe,
            Pull::Left => egui::CursorIcon::ResizeHorizontal,
        }
    }
}

/// What the drag holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Held {
    /// The box of the constant of the input `port`, by its index in [`Drawing::ports`], taken off its terminal.
    Lift { port: usize },
    /// The corner or the left edge of a text or an array written on the input `port`.
    Inline { port: usize },
    /// The corner or the left edge of the named constant `placed`, a text or an array, by its index in [`Drawing::placed`].
    Named { placed: usize },
}

/// What a press near a constant takes, before what it is on (notation 2.7): its corner or its left edge, which give its
/// box another size, or the dot right of a box written on a terminal, where a wire to a second input starts, with its
/// input by its index in [`Drawing::ports`]. Each with the box, in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Handle {
    Size(Pull, Held, Rect),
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
    pub refused: Option<Said>,
}

/// A constant dragged, or asked of the host and not drawn yet.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Lifting {
    pub held: Held,
    /// What of it a drag that gives it another size pulls; [`Pull::Corner`] for one that takes it off its terminal.
    pub pull: Pull,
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
    let held = matches!(found.holds, Holds::Constant(_)) && !found.literal.is_empty() && lifts_constant(drawing, found);
    found.constant.filter(|_| held).map(units)
}

/// Whether a constant is an array, as the file writes it.
fn is_array(literal: &str) -> bool {
    literal.starts_with('[')
}

/// The dot right of the box of `area`, where a wire to a second input starts, in units.
pub(crate) fn dot_of(area: Rect) -> Pos2 {
    Pos2::new(area.max.x + DOT_GAP, area.center().y)
}

/// The corner, the left edge or the dot of a constant under `unit` (notation 2.7), as a press takes them, in that order.
/// `reach` is how far from them a press takes them, in units: outside the box for a corner, no more than a third of its
/// height, which leaves its dot to the press beside it; never inside the box for a dot, so that a small zoom leaves the
/// box to its drag. `shown` says whether a node shows.
pub(crate) fn handle_under(
    drawing: &Drawing,
    unit: Pos2,
    reach: f32,
    visible: &dyn Fn(Option<usize>) -> bool,
    shown: &dyn Fn(usize) -> bool,
) -> Option<Handle> {
    // On the strokes drawn in the corner of the box, over the scroll bar of an array too (notation 2.7, "Size"), both
    // ends of a stroke being `INSET` from an edge, and 1 more for its thickness; or just outside the box, near the corner.
    let near_corner = |area: Rect| {
        let inside = area.max - unit;
        if area.contains(unit) {
            inside.x + inside.y <= strokes(area.height()).last().copied().unwrap_or_default() + 2.0 * INSET + 1.0
        } else {
            inside.abs().max_elem() <= reach.min(area.height() / 3.0).max(CORNER)
        }
    };
    let near_left = |area: Rect| {
        let inside = EDGE.max(reach).min(area.width() / 4.0);
        area.y_range().contains(unit.y) && (-OUTSIDE..=inside).contains(&(unit.x - area.min.x))
    };
    // An array on one line has its corner alone: enlarged, it has a line for each element, which its width does not say.
    let pulled = |area: Rect, one_line_array: bool| {
        if near_corner(area) { Some(Pull::Corner) } else { (!one_line_array && near_left(area)).then_some(Pull::Left) }
    };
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
    let sized = (0..drawing.ports.len())
        .filter(|&port| drawing.ports.get(port).is_some_and(|found| found.enlarges))
        .find_map(|port| {
            let array = is_array(&drawing.ports.get(port)?.literal);
            let area = inline(port, &|area, _| pulled(area, array).is_some())?;
            Some(Handle::Size(pulled(area, array)?, Held::Inline { port }, area))
        })
        .or_else(|| {
            drawing.placed.iter().enumerate().find_map(|(placed, found)| {
                let area = found.constant.map(units).filter(|_| found.box_size.is_some())?;
                let pull = pulled(area, found.array.is_none() && is_array(&found.literal))?;
                (!found.name.is_empty() && shown(placed)).then_some(Handle::Size(pull, Held::Named { placed }, area))
            })
        });
    // The nearest dot, of the few that reach it.
    sized.or_else(|| {
        (0..drawing.ports.len())
            .filter_map(|port| inline(port, &near_dot).map(|area| (port, area)))
            .min_by(|a, b| dot_of(a.1).distance(unit).total_cmp(&dot_of(b.1).distance(unit)))
            .map(|(port, area)| Handle::Dot(port, area))
    })
}

/// Why the text of a call under `unit` stays where it is (notation 2.7, "What stays in its place"): the template of a
/// `string.format` or an error category, which no wire could bring, are neither moved nor enlarged. None elsewhere.
pub(crate) fn stays_under(drawing: &Drawing, unit: Pos2, visible: &dyn Fn(Option<usize>) -> bool, shown: &dyn Fn(usize) -> bool) -> Option<Said> {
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
        Some(says!("The template of a string.format is text of the call: it stays on its node"))
    } else if category() {
        Some(says!("An error category is text of the call: it stays on its node"))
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
        Some(Lifting { held: Held::Lift { port }, pull: Pull::Corner, area, from, at: from, state: State::Dragging, landing: None })
    }

    /// The corner or the left edge of the box `area` of `held`, pressed at `from`.
    pub fn size_of(pull: Pull, held: Held, area: Rect, from: Pos2) -> Lifting {
        Lifting { held, pull, area, from, at: from, state: State::Dragging, landing: None }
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
            Some(says!("A constant goes in the frame of its node or in one around it, where its input sees it"))
        } else if frame.is_none() {
            Some(says!("No command names this frame: drop the constant in another one"))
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

    /// Where the left edge puts the constant, as `node.place` takes it, and the size it gives its box, in units (notation
    /// 2.7, "Size"): the constant on the grid, and the right edge of its box where it was. None when the drawing does not
    /// say where it is.
    fn widened(&self, drawing: &Drawing) -> Option<((i64, i64), (i64, i64))> {
        let grid = GRID as i64;
        let least = NODE_HEIGHT / 100;
        let width = self.area.width().round() as i64;
        // Where the named constant is, or would be with its box where the one on the terminal stands, its middle kept.
        let (x, y) = match self.held {
            Held::Named { placed } => drawing.in_frame(placed).map(|(x, y)| (rerouting::unit(x), rerouting::unit(y)))?,
            Held::Lift { .. } => return None,
            Held::Inline { port } => {
                let body = drawing.ports.get(port)?.body;
                let origin = unit(drawing.bodies.get(body)?.origin);
                let corner = self.area.left_center() - Vec2::new(0.0, least as f32 / 2.0);
                ((corner.x - origin.x).round() as i64, snapped(drawing, body, corner).1)
            }
        };
        let most = (x + width - least).div_euclid(grid) * grid;
        let to = (((x as f32 + self.moved().x) / GRID).round() as i64 * grid).min(most);
        let height = (self.area.height().round() as i64).max(least);
        Some(((to, y), (x + width - to, height)))
    }

    /// The box as the corner or the left edge leaves it, in units.
    pub fn enlarged(&self, drawing: &Drawing) -> Rect {
        let sized = |(width, height): (i64, i64)| Vec2::new(width as f32, height as f32);
        let widened = if self.pull == Pull::Left { self.widened(drawing) } else { None };
        match widened {
            Some((_, size)) => {
                let size = sized(size);
                Rect::from_min_size(Pos2::new(self.area.max.x - size.x, self.area.min.y), size)
            }
            None => Rect::from_min_size(self.area.min, sized(self.size())),
        }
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
    pub fn intent(&self, drawing: &Drawing) -> Result<Option<crate::Intent>, Said> {
        match self.held {
            Held::Lift { port } => {
                let Some(landing) = &self.landing else { return Ok(None) };
                if let Some(refused) = &landing.refused {
                    return Err(refused.clone());
                }
                let (Some(input), Some(within)) = (drawing.ports.get(port), landing.frame.clone()) else { return Ok(None) };
                Ok(Some(named(drawing, input, Some(landing.at), within, None)))
            }
            _ if self.pull == Pull::Left => Ok(self.widen(drawing)),
            _ if !self.resized(drawing) => Ok(None),
            Held::Named { placed } => {
                let constant = drawing.placed.get(placed).map(|found| found.name.clone()).unwrap_or_default();
                Ok(Some(crate::Intent::ResizeConstant { constant, size: self.size(), at: None }))
            }
            Held::Inline { port } => {
                // Enlarged where it stands, its box from the corner of the named constant (2.7, "Size").
                let Some(input) = drawing.ports.get(port) else { return Ok(None) };
                let Some(within) = in_frame_of(drawing, input.body) else { return Ok(None) };
                let at = snapped(drawing, input.body, self.area.min);
                Ok(Some(named(drawing, input, Some(at), within, Some(self.size()))))
            }
        }
    }

    /// What the drop of the left edge asks for: nothing when it was let go within half a step of where it was pressed.
    fn widen(&self, drawing: &Drawing) -> Option<crate::Intent> {
        if self.moved().x.abs() < GRID / 2.0 {
            return None;
        }
        let (at, size) = self.widened(drawing)?;
        match self.held {
            Held::Lift { .. } => None,
            Held::Named { placed } => {
                let constant = drawing.placed.get(placed)?.name.clone();
                (size.0 != self.area.width().round() as i64).then_some(crate::Intent::ResizeConstant { constant, size, at: Some(at) })
            }
            Held::Inline { port } => {
                let input = drawing.ports.get(port)?;
                Some(named(drawing, input, Some(at), in_frame_of(drawing, input.body)?, Some(size)))
            }
        }
    }
}

/// "Detach the constant" of the context menu of the input `port` (notation 2.6): the named constant that a drag makes of the
/// constant it holds, in the frame of its node, where the automatic placement puts it. None where no drag takes one.
pub(crate) fn detached(drawing: &Drawing, port: usize) -> Option<crate::Intent> {
    inline_box(drawing, port)?;
    let input = drawing.ports.get(port)?;
    Some(named(drawing, input, None, in_frame_of(drawing, input.body)?, None))
}

/// Why "Attach to its input" is greyed (notation 2.6).
fn takes_none() -> Said {
    says!(
        "What reads it, such as an output of the function, the header of a structure, an `after:`, an array written in a call \
         or a line that gives it a new name, takes no constant"
    )
}

/// "Attach to its input" of the context menu of the named constant `placed` (notation 2.6): its value written on the input
/// that reads it, the constant deleted, whatever its name and its size; or why it cannot go back, an open wire that leaves the
/// constant last. None for another node.
pub(crate) fn attached(drawing: &Drawing, placed: usize) -> Option<Result<crate::Intent, Said>> {
    let node = drawing.placed.get(placed)?;
    // A text or an array too long for a field has no literal, but a size; a construction folded has neither.
    let is_constant = if node.literal.is_empty() { node.box_size.is_some() } else { node.literal != "?" };
    if !is_constant || node.name.is_empty() {
        return None;
    }
    // The constant of a `next` line, a node of its body, gives no value of a name.
    let from = drawing.ports.iter().position(|port| port.placed == Some(placed) && !port.input && !port.value.is_empty())?;
    let name = &drawing.ports.get(from)?.value;
    Some(only_reader(drawing, node, from).and_then(|reader| {
        if node.literal.is_empty() {
            return Err(cut_constant_why());
        }
        if node.open_wire {
            return Err(says!("A wire of `{name}` is left open: remove it first", name));
        }
        Ok(crate::Intent::PutBack { constant: node.name.clone(), to: reader.name.clone(), arm: arm_of(reader), value: node.literal.clone() })
    }))
}

/// The input that alone reads the named constant `node`, whose output is `from`, when it takes a constant from the canvas. The
/// drawing counts every place that names the constant, also those that no input shows: an `after:`, a line that gives it a
/// second name.
fn only_reader<'d>(drawing: &'d Drawing, node: &Placed, from: usize) -> Result<&'d Port, Said> {
    let name = drawing.ports.get(from).map(|port| &port.value);
    // The constant does not go back through the line of a second name.
    let mut readers = readers_of(drawing, from).filter_map(|at| drawing.ports.get(at)).filter(|reader| Some(&reader.value) == name);
    match (readers.next(), readers.next()) {
        (Some(reader), None) if node.times_named == 1 => {
            // An array written there that holds the constant (`[k, 2.0]`) has its box and its text, which a wire alone has not:
            // the value would take the place of the whole array.
            let in_an_array = !reader.literal.is_empty() || reader.constant.is_some();
            if takes_constant(drawing, reader) && !in_an_array { Ok(reader) } else { Err(takes_none()) }
        }
        (Some(_), _) => Err(says!("Several places read it: its value goes back on one alone")),
        (None, _) => Err(if node.times_named > 0 { takes_none() } else { says!("Nothing reads it: it has no input to go back to") }),
    }
}

/// The named constant that the constant of `input` becomes at `at` in the frame `within`, of `size` when its corner made it
/// (notation 2.7): named after that input, or `constant` when that says nothing (N-14, numbered when taken).
fn named(drawing: &Drawing, input: &Port, at: Option<(i64, i64)>, within: InFrame, size: Option<(i64, i64)>) -> crate::Intent {
    let name = crate::signature::fresh(crate::signature::constant_base(&input.caption), &crate::signature::names_taken(drawing));
    crate::Intent::NamedConstant {
        value: input.literal.clone(),
        name,
        at,
        within,
        first: (input.name.clone(), arm_of(input)),
        second: None,
        size,
        replace: false,
        accept_mismatch: false,
    }
}
