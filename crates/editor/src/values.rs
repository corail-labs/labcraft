//! The values of a variadic call or an array by hand (notation 2.6): its bottom edge dragged down adds holes
//! (`input.add_value`), up removes values from the bottom (`input.remove_value`), one per place of 8. Nothing is written
//! while the edge moves: the canvas shows the block where it goes, its new holes, and what the drop would remove.

use egui::{Pos2, Rect, Vec2};
use labcraft_diagram::{Drawing, Holds, Port};

use crate::select::{self, Index};
use crate::sizing::State;
use crate::wiring;
use labcraft_diagram::style;

/// How far from the bottom edge of the block a press takes it, inside or out, in units: a band of 4 across it, under
/// the place of its last terminal, which is 8 above the edge.
const BAND: f32 = 2.0;

/// The most holes one drop adds: what `input.add_value` takes as `count` (commands.md).
const MOST_ADDED: usize = 256;

/// The block whose bottom edge is under `at`, in units: a variadic call or an array in compact view.
pub(crate) fn edge_at(drawing: &Drawing, index: &Index, at: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<usize> {
    // The node under the point, or just above it when the point is on the outer half of the band.
    let placed = select::node_at(drawing, index, at, visible).or_else(|| select::node_at(drawing, index, at - Vec2::new(0.0, BAND), visible))?;
    let found = drawing.placed.get(placed)?;
    if found.values.is_empty() {
        return None;
    }
    let area = select::node_rect(drawing, placed)?;
    ((at.y - area.max.y).abs() <= BAND && at.x >= area.min.x && at.x <= area.max.x).then_some(placed)
}

/// A drag of the bottom edge under way.
#[derive(Clone, Debug)]
pub(crate) struct Growing {
    pub placed: usize,
    pub state: State,
    /// Where the press was, in units.
    from: Pos2,
    /// The box of the block when the drag started, in units.
    area: Rect,
    /// The values it gives, from the top, by their index in [`Drawing::ports`].
    values: Vec<usize>,
    /// The fewest values it keeps: none for a variadic parameter (spec 5.4), one for an array, whose `[]` has no type.
    least: usize,
    /// How many values it will give.
    pub count: usize,
    /// Its other inputs, which take the lines above its values, and its outputs, in lines (notation 3.1).
    fixed: usize,
    outputs: usize,
    /// Between two lines, `node.pitch`, and above the first, in units (notation 3.2).
    pitch: f32,
    margin: f32,
}

impl Growing {
    pub fn new(drawing: &Drawing, placed: usize, from: Pos2) -> Option<Growing> {
        let found = drawing.placed.get(placed)?;
        if found.values.is_empty() {
            return None;
        }
        let mut values: Vec<usize> = (0..drawing.ports.len())
            .filter(|&port| drawing.ports.get(port).is_some_and(|port| port.placed == Some(placed) && port.input && port.removable))
            .collect();
        values.sort_by_key(|&port| drawing.ports.get(port).map_or(0, |port| port.y));
        // `e3.errs` names a variadic parameter; `k`, an array (a node is named by an identifier, which has no dot).
        let least = usize::from(!found.values.contains('.'));
        let area = select::node_rect(drawing, placed)?;
        let count = values.len();
        let own = |input: bool| drawing.ports.iter().filter(move |port| port.placed == Some(placed) && port.input == input && !port.order);
        let fixed = own(true).filter(|port| !port.removable).count();
        let outputs = own(false).count();
        let (pitch, margin) = (style::compact_pitch() as f32 / 100.0, style::grid() as f32 / 100.0);
        Some(Growing { placed, state: State::Dragging, from, area, values, least, count, fixed, outputs, pitch, margin })
    }

    /// The pointer at `at`, in units: a value per whole place (`node.pitch`) that the edge moves, never under the least.
    pub fn set_at(&mut self, at: Pos2) {
        let steps = ((at.y - self.from.y) / self.pitch).round() as i64;
        let count = i64::try_from(self.values.len()).unwrap_or(i64::MAX).saturating_add(steps);
        // `input.add_value` adds 256 at most (commands.md).
        self.count = usize::try_from(count).unwrap_or(0).max(self.least).min(self.values.len().saturating_add(MOST_ADDED));
    }

    pub fn changed(&self) -> bool {
        self.count != self.values.len()
    }

    /// How many holes the drop adds.
    fn added(&self) -> usize {
        self.count.saturating_sub(self.values.len())
    }

    /// The terminals that the drop removes, the last first, as the edge takes them.
    fn removed_ports<'a>(&'a self, drawing: &'a Drawing) -> impl Iterator<Item = &'a Port> {
        self.removed().iter().rev().filter_map(|&port| drawing.ports.get(port))
    }

    /// The box where the block goes, in units: one place per line, its values after its other inputs, beside its
    /// outputs, one place at least (notation 3.2).
    pub fn area(&self) -> Rect {
        let lines = (self.fixed + self.count).max(self.outputs).max(1);
        let bottom = self.area.min.y + 2.0 * self.margin + self.pitch * (lines - 1) as f32;
        Rect::from_min_max(self.area.min, Pos2::new(self.area.max.x, bottom))
    }

    /// Where the holes that the drop adds go, in units: the places after the last value, on the left edge.
    pub fn holes(&self, drawing: &Drawing) -> Vec<Pos2> {
        // After the last value, or, with none, on the line after the other inputs.
        let last = self.values.last().and_then(|&port| drawing.ports.get(port)).map(|port| wiring::centre(port).y);
        let before = last.unwrap_or(self.area.min.y + self.margin + self.pitch * (self.fixed as f32 - 1.0));
        (0..self.added()).map(|index| Pos2::new(self.area.min.x, before + self.pitch * (index + 1) as f32)).collect()
    }

    /// The terminals that the drop removes, from the top, by their index in [`Drawing::ports`].
    pub fn removed(&self) -> &[usize] {
        self.values.get(self.count.min(self.values.len())..).unwrap_or(&[])
    }

    /// What the drop does, as the status bar says it once done: the label of its step of undo.
    pub fn said(&self, drawing: &Drawing) -> String {
        let added = self.added();
        if added > 0 {
            return if added == 1 { "Add a hole".to_owned() } else { format!("Add {added} holes") };
        }
        let what: Vec<String> = self.removed_ports(drawing).map(|port| removed_text(&port.holds, &port.value)).collect();
        format!("Remove {}", join(&what))
    }

    /// The commands of the drop: `to` and how many holes to add, and the values to remove, from the bottom, so that
    /// each name still holds when its turn comes.
    pub fn commands(&self, drawing: &Drawing) -> (String, usize, Vec<String>) {
        let to = drawing.placed.get(self.placed).map(|found| found.values.clone()).unwrap_or_default();
        let removed = self.removed_ports(drawing).map(|port| port.name.clone()).collect();
        (to, self.added(), removed)
    }
}

/// "Remove value", or Delete, on a value of a variadic parameter or an element of an array (notation 2.6): the values
/// after it move up one place. Its name, as `input.remove_value` takes it, and the label of the step.
pub(crate) fn remove_one(drawing: &Drawing, port: usize) -> Option<(String, String)> {
    let found = drawing.ports.get(port).filter(|found| found.removable && !found.name.is_empty())?;
    Some((found.name.clone(), format!("Remove {}", removed_text(&found.holds, &found.value))))
}

/// A value that goes, as the status bar names it: `e2` with its wire, the constant `"-"`, a hole.
pub(crate) fn removed_text(holds: &Holds, value: &str) -> String {
    match holds {
        Holds::Wire if !value.is_empty() => format!("`{value}` with its wire"),
        Holds::Wire => "a value with its wire".to_owned(),
        Holds::Constant(constant) => format!("the constant `{constant}`"),
        Holds::Hole | Holds::Missing => "a hole".to_owned(),
        Holds::Default(_) | Holds::Nothing => "a value".to_owned(),
    }
}

/// `a`, `a and b`, `a, b and c`.
fn join(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [head @ .., last] => format!("{} and {last}", head.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn growing(values: usize, least: usize) -> Growing {
        Growing {
            placed: 0,
            state: State::Dragging,
            from: Pos2::new(20.0, 40.0),
            area: Rect::from_min_max(Pos2::new(0.0, 0.0), Pos2::new(40.0, 40.0)),
            values: (0..values).collect(),
            least,
            count: values,
            fixed: 0,
            outputs: 1,
            pitch: 8.0,
            margin: 8.0,
        }
    }

    #[test]
    fn a_value_per_place_of_the_edge_never_under_the_least() {
        let mut three = growing(3, 0);
        // 13 down rounds to two places of 8: two holes, five lines, 8 above the first and below the last.
        three.set_at(Pos2::new(20.0, 53.0));
        assert_eq!(three.count, 5);
        assert_eq!(three.area().max.y, 48.0);
        // Up past every value: none at all for a variadic parameter, its block one place high.
        three.set_at(Pos2::new(20.0, -40.0));
        assert_eq!(three.count, 0);
        assert_eq!(three.area().max.y, 16.0);
        assert_eq!(three.removed(), [0, 1, 2]);
        let mut array = growing(2, 1);
        array.set_at(Pos2::new(20.0, 0.0));
        assert_eq!(array.count, 1);
        array.set_at(Pos2::new(20.0, 43.0));
        assert!(!array.changed());
        // None yet, after a required input: the first hole on the line after it, the block two lines high.
        let mut empty = Growing { fixed: 1, ..growing(0, 0) };
        empty.set_at(Pos2::new(20.0, 48.0));
        assert_eq!(empty.count, 1);
        assert_eq!(empty.area().max.y, 24.0);
        assert_eq!(empty.holes(&Drawing::default()), [Pos2::new(0.0, 16.0)]);
    }

    #[test]
    fn what_goes_is_named_as_the_status_bar_says_it() {
        assert_eq!(removed_text(&Holds::Wire, "e2"), "`e2` with its wire");
        assert_eq!(removed_text(&Holds::Hole, ""), "a hole");
        assert_eq!(removed_text(&Holds::Constant("\"-\"".to_owned()), ""), "the constant `\"-\"`");
        assert_eq!(join(&["a hole".to_owned(), "`e2` with its wire".to_owned()]), "a hole and `e2` with its wire");
        assert_eq!(join(&["a".to_owned(), "b".to_owned(), "c".to_owned()]), "a, b and c");
    }
}
