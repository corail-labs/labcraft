//! The disc of an error on the canvas (diagram-editing.md 2.5): on a node with an error and on the tab that leads to one, never smaller
//! than [`LEAST`] on the screen, and on a node just added once the user leaves it.

use std::sync::Arc;

use egui::{Pos2, Vec2};
use labcraft_diagram::{DISC, Disc, Drawing};

use crate::Selection;

/// The least size across of a disc, in points of the screen *(proposed)*.
const LEAST: f32 = 10.0;

/// The discs of a drawing, found once for it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Discs {
    /// The generation of the drawing they were found on, and the node that waited for its own.
    of: Option<(u64, Option<usize>)>,
    pub(crate) discs: Arc<[Disc]>,
    /// By arm in tabs, whether it holds an error.
    arms: Vec<bool>,
    added: Option<Added>,
}

/// The node added last, which the user has not left.
#[derive(Clone, Debug)]
struct Added {
    name: String,
    /// Its key, once a drawing has it: a node named by its line, `@7`, moves with the lines above it.
    key: Option<String>,
    /// What was selected as it came, or the node itself since: any other selection leaves it.
    selection: Option<Selection>,
}

impl Discs {
    pub(crate) fn added(&mut self, node: &str) {
        self.added = Some(Added { name: node.to_owned(), key: None, selection: None });
    }

    /// Follows the names that a command changed, each with the new one.
    pub(crate) fn renamed(&mut self, renamed: &[(String, String)]) {
        let Some(added) = &mut self.added else { return };
        let Some((from, to)) = renamed.iter().find(|(from, _)| *from == added.name) else { return };
        for node in added.selection.iter_mut().flat_map(|selection| &mut selection.nodes).filter(|node| *node == from) {
            node.clone_from(to);
        }
        added.name.clone_from(to);
    }

    /// Finds the discs of `drawing`, the one of `generation`, while `selection` is the one shown.
    pub(crate) fn follow(&mut self, drawing: &Drawing, generation: u64, selection: &Selection) {
        let waiting = self.added.as_mut().and_then(|added| added.find(drawing));
        if let Some(added) = &mut self.added {
            let itself = waiting.and_then(|at| drawing.placed.get(at)).is_some_and(|node| selection.nodes == [node.name.as_str()]);
            if itself || added.selection.is_none() {
                added.selection = Some(selection.clone());
            } else if added.selection.as_ref() != Some(selection) {
                self.added = None;
            }
        }
        let waiting = waiting.filter(|_| self.added.is_some());
        if self.of != Some((generation, waiting)) {
            self.discs = drawing.discs(waiting).into();
            self.arms = drawing.arms_at_fault(waiting);
            self.of = Some((generation, waiting));
        }
    }

    pub(crate) fn arm_is_at_fault(&self, arm: usize) -> bool {
        self.arms.get(arm).copied().unwrap_or(false)
    }
}

impl Added {
    fn find(&mut self, drawing: &Drawing) -> Option<usize> {
        let by_name = drawing.placed.iter().position(|node| node.name == self.name);
        let by_key = drawing.placed.iter().position(|node| Some(&node.key) == self.key.as_ref());
        let found = if self.name.starts_with('@') { by_key.or(by_name) } else { by_name.or(by_key) }?;
        self.key = drawing.placed.get(found).map(|node| node.key.clone());
        Some(found)
    }
}

/// Where the centre of a disc is painted, that of its place being at `at` on the screen, and its scale: below [`LEAST`], it grows up and to
/// the right, away from what it is on.
pub(crate) fn placed(at: Pos2, zoom: f32) -> (Pos2, f32) {
    let scale = scale(zoom);
    let more = DISC as f32 / 100.0 * (scale - zoom);
    (at + Vec2::new(more, -more), scale)
}

/// The scale of a disc at `zoom`. Its shapes are laid out at that of the step, not at the step: the edge of a circle of less than a point
/// would fill it.
pub(crate) fn scale(zoom: f32) -> f32 {
    zoom.max(LEAST / (2.0 * DISC as f32 / 100.0))
}
