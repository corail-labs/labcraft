//! A move under way (notation 2.4 and 2.6): nodes dragged, or moved by Ctrl and the arrows, shown where they go with the
//! wires that reach them routed again by the preview of `diagram`, until the host writes the move and the new drawing
//! comes (architecture 12.4). Nothing is written meanwhile.

use std::collections::HashMap;
use std::sync::Arc;

use egui::{Pos2, Vec2};
use labcraft_diagram::{Drawing, Preview, Reframing, Shape, preview, reframing};

use crate::frames::InFrame;
use crate::paint::Painted;
use crate::rerouting::{snap, unit};

/// One step of the grid of 8: a drag moves by whole steps, and so does Ctrl with an arrow (notation 2.6).
pub(crate) const GRID: f32 = 8.0;
/// A run of presses of Ctrl and an arrow ends a second after the last one (notation 2.6).
pub(crate) const RUN_SECONDS: f64 = 1.0;
/// A move asked for keeps its nodes where they went this long at most, waiting for the new drawing (300 ms
/// *(proposed)*, architecture 12.4).
pub(crate) const ASKED_SECONDS: f64 = 3.0;

/// How the move goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum State {
    /// The primary button holds the nodes, from where it pressed, in units.
    Dragging { from: Pos2 },
    /// A run of presses of Ctrl and an arrow, the last one at this time.
    Keys { last: f64 },
    /// Asked of the host: the nodes stay where they went until the new drawing comes, or the host says it failed.
    Asked,
    /// Held by the host, which moves them itself ([`crate::Canvas::hold_move`]): the timing of `LABCRAFT_FRAMES`.
    Held,
}

pub(crate) struct Moving {
    /// The nodes moved, by their index in [`Drawing::placed`]; the first leads the move, the one a drag holds: it lands on
    /// the grid of 8 of its frame, where `node.move` puts it (notation 2.4).
    pub nodes: Vec<usize>,
    /// How far, in units, on the grid.
    pub by: (i64, i64),
    pub state: State,
    pub preview: Preview,
    /// What is painted of each wire of the preview, for `by`.
    pub painted: HashMap<usize, Arc<Painted>>,
    /// The place of each wire of the preview in it, by its group: in `wires`, or in `others` (true).
    pub rerouted: HashMap<usize, (bool, usize)>,
    /// When the canvas first saw the move asked for, by the time of egui.
    pub asked_at: Option<f64>,
    /// The frame that a drag would move the nodes into, under the pointer (notation 2.4, "Moving nodes into another
    /// frame"); none when the drop keeps them in their frame.
    pub entering: Option<Entering>,
    /// A named constant dragged alone onto the place it would have on its terminal: the drop writes it there again
    /// (notation 2.7, "Moving").
    pub homing: bool,
}

/// The place of each wire of `preview` in it, by its group: in `wires`, or in `others` (true).
fn rerouted(preview: &Preview) -> HashMap<usize, (bool, usize)> {
    let wires = preview.wires.iter().enumerate().map(|(at, (group, _))| (*group, (false, at)));
    wires.chain(preview.others.iter().enumerate().map(|(at, (group, _))| (*group, (true, at)))).collect()
}

/// Another frame under the pointer of a drag, which the drop moves the nodes into (`node.reframe`).
pub(crate) struct Entering {
    /// Its body, by its index in the drawing, and as a command names it.
    pub body: usize,
    pub frame: InFrame,
    /// What it would do with the nodes, judged once for the frame.
    pub verdict: Reframing,
    /// Where the pointer is, in units: the reason of a refusal, or the passages out of loops, show beside it.
    pub pointer: Pos2,
}

impl Moving {
    pub fn new(drawing: &Drawing, nodes: Vec<usize>, state: State) -> Moving {
        let preview = preview(drawing, &nodes, (0, 0));
        let rerouted = rerouted(&preview);
        Moving { nodes, by: (0, 0), state, preview, painted: HashMap::new(), rerouted, asked_at: None, entering: None, homing: false }
    }

    /// The frame under the pointer that the drop would move the nodes into, by its body and as a command names it, or
    /// none: it is judged when it changes, and the nodes then land on its grid.
    pub fn enter(&mut self, drawing: &Drawing, entering: Option<(usize, InFrame)>, pointer: Pos2) {
        let Some((body, frame)) = entering else {
            self.entering = None;
            return;
        };
        if let Some(known) = self.entering.as_mut().filter(|known| known.body == body) {
            known.pointer = pointer;
            return;
        }
        let verdict = reframing(drawing, &self.nodes, body);
        self.entering = Some(Entering { body, frame, verdict, pointer });
    }

    /// Where the first node is in the frame it lands in, its own or the one it enters, in hundredths from its origin.
    fn lead_in_frame(&self, drawing: &Drawing) -> Option<(i64, i64)> {
        let lead = *self.nodes.first()?;
        match &self.entering {
            Some(entering) => drawing.in_frame_of(lead, entering.body),
            None => drawing.in_frame(lead),
        }
    }

    /// Where the drop puts the first node in the frame it enters, in units from its origin: `at` of `node.reframe`.
    pub fn landed(&self, drawing: &Drawing) -> (i64, i64) {
        let (x, y) = self.lead_in_frame(drawing).unwrap_or_default();
        (unit(x) + self.by.0, unit(y) + self.by.1)
    }

    /// Moves by about `by`, whole steps of the grid in units: as far as puts the first node on the nearest point of the
    /// grid of 8 of its frame, counted from its origin, the others going as far, as `node.move` moves them (notation 2.4),
    /// so that the preview shows them where the drop writes them; on the grid of the frame it enters, when it enters one,
    /// as `node.reframe` places them. A move by nothing stays one. The preview follows.
    pub fn set_by(&mut self, drawing: &Drawing, by: (i64, i64)) {
        let by = match self.lead_in_frame(drawing) {
            Some((x, y)) if by != (0, 0) => {
                let (x, y) = (unit(x), unit(y));
                let land = |from: i64, by: i64| snap(from.saturating_add(by).saturating_mul(100), 0) / 100 - from;
                (land(x, by.0), land(y, by.1))
            }
            _ => by,
        };
        self.homing = false;
        self.apply(drawing, by);
    }

    /// A named constant dragged alone by `moved`, in units, to within a step of the box it would have on its terminal goes
    /// there, its right edge and its middle on theirs, off the grid (notation 2.7, "Moving"): whether it does. Not onto a
    /// terminal in an arm that `visible` hides.
    pub fn try_home(&mut self, drawing: &Drawing, moved: Vec2, visible: &dyn Fn(Option<usize>) -> bool) -> bool {
        let home = match self.nodes.as_slice() {
            [lead] => drawing.placed.get(*lead).and_then(|found| {
                let home = found.home.as_ref().filter(|home| visible(home.within))?;
                Some((found.constant?, home.area))
            }),
            _ => None,
        };
        let Some(((x, y, width, height), (home_x, home_y, home_width, home_height))) = home else { return false };
        let by = (unit(home_x + home_width - x - width), unit(home_y + home_height / 2 - y - height / 2));
        if (moved.x - by.0 as f32).abs() > GRID || (moved.y - by.1 as f32).abs() > GRID {
            return false;
        }
        self.entering = None;
        self.homing = true;
        self.apply(drawing, by);
        true
    }

    /// What the drop of a named constant brought onto its terminal asks for: its value written there again, the constant
    /// deleted (notation 2.7, "Moving"); none for another move.
    pub fn put_back(&self, drawing: &Drawing) -> Option<crate::Intent> {
        let found = self.nodes.first().and_then(|&lead| drawing.placed.get(lead)).filter(|_| self.homing)?;
        let home = found.home.as_ref()?;
        Some(crate::Intent::PutBack { constant: found.name.clone(), to: home.to.clone(), value: found.literal.clone() })
    }

    /// Moves by `by`, in units, the preview following.
    fn apply(&mut self, drawing: &Drawing, by: (i64, i64)) {
        if by == self.by {
            return;
        }
        self.by = by;
        self.preview = preview(drawing, &self.nodes, (by.0 * 100, by.1 * 100));
        self.rerouted = rerouted(&self.preview);
        self.painted.clear();
    }

    /// The shapes that stand for the wire of group `group` meanwhile, if the preview draws it otherwise: the other wires
    /// of the body only while the drop stays in the frame of the nodes, neither entering another one nor putting a
    /// constant back on its terminal, after which they keep their routes (#707).
    pub fn rerouted(&self, group: usize) -> Option<&[Shape]> {
        let &(other, at) = self.rerouted.get(&group)?;
        let list = if other {
            if self.entering.is_some() || self.homing {
                return None;
            }
            &self.preview.others
        } else {
            &self.preview.wires
        };
        Some(list.get(at).map(|(_, shapes)| shapes.as_slice()).unwrap_or_default())
    }

    /// Whether it moves these nodes, in any order: a drag puts the node it holds first.
    pub fn moves(&self, nodes: &[usize]) -> bool {
        self.nodes.len() == nodes.len() && nodes.iter().all(|node| self.nodes.contains(node))
    }

    /// The same move over a new drawing, its nodes found again by their keys; none when one of them is gone.
    pub fn again(&self, old: &Drawing, new: &Drawing) -> Option<Moving> {
        let nodes: Vec<usize> = self
            .nodes
            .iter()
            .map(|&at| {
                let key = &old.placed.get(at)?.key;
                new.placed.iter().position(|placed| placed.key == *key)
            })
            .collect::<Option<Vec<usize>>>()?;
        let mut moving = Moving::new(new, nodes, self.state);
        // A constant on its terminal stays there, if the new drawing still has that place.
        let by = Vec2::new(self.by.0 as f32, self.by.1 as f32);
        if !(self.homing && moving.try_home(new, by, &|_| true)) {
            moving.set_by(new, self.by);
        }
        Some(moving)
    }

    /// Where each node stands from its place, by its index in [`Drawing::placed`].
    pub fn offsets(&self, count: usize) -> Vec<Vec2> {
        let by = Vec2::new(self.by.0 as f32, self.by.1 as f32);
        (0..count).map(|at| if self.preview.carried.contains(&at) { by } else { Vec2::ZERO }).collect()
    }

    /// The offset of the wires of a body: those inside a structure moved go with it.
    pub fn body_offset(&self, body: usize) -> Vec2 {
        if self.preview.bodies.contains(&body) { Vec2::new(self.by.0 as f32, self.by.1 as f32) } else { Vec2::ZERO }
    }
}

/// A distance dragged, in units, to whole steps of the grid.
pub(crate) fn snapped(delta: Vec2) -> (i64, i64) {
    let step = |value: f32| ((value / GRID).round() * GRID) as i64;
    (step(delta.x), step(delta.y))
}

#[cfg(test)]
mod tests {
    use super::snapped;
    use egui::Vec2;

    #[test]
    fn a_drag_moves_by_whole_steps_of_the_grid() {
        assert_eq!(snapped(Vec2::new(3.9, -4.1)), (0, -8));
        assert_eq!(snapped(Vec2::new(12.0, 100.0)), (16, 104));
    }
}
