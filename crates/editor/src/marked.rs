//! What a search found on the drawing (ide.md 3 and 4): a halo around each node, and around the name of each terminal of the function,
//! under the selection, which shows over it. The host says what, by the names that a command takes, and in which colour.

use egui::{Color32, Pos2, Rect, Stroke, Vec2};
use labcraft_diagram::Drawing;

use crate::select::{self, Hit, Index};
use crate::signature;

/// What the host marks as found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub nodes: Vec<String>,
    /// The terminals of the frame of the function (`input limit`, `output err`).
    pub terminals: Vec<String>,
    pub colour: Color32,
}

/// The marks on a drawing, found once for it.
#[derive(Clone, Debug, Default)]
pub(crate) struct Marked {
    of: Option<(u64, std::sync::Arc<Marks>)>,
    /// By their index in [`Drawing::placed`], each with its box, in units.
    nodes: Vec<(usize, Rect)>,
    /// By their index in [`Drawing::hints`], each with its box, in units.
    terminals: Vec<(usize, Rect)>,
}

impl Marked {
    /// Finds `marks` on `drawing`, the one of `generation`, unless they were found there already.
    pub(crate) fn follow(&mut self, drawing: &Drawing, index: &Index, generation: u64, marks: &std::sync::Arc<Marks>) {
        if self.of.as_ref().is_some_and(|(at, of)| *at == generation && of == marks) {
            return;
        }
        let selection = select::Selection { nodes: marks.nodes.clone(), terminals: marks.terminals.clone(), wires: Vec::new() };
        self.nodes = index.find(drawing, &selection).nodes.into_iter().filter_map(|at| Some((at, select::node_rect(drawing, at)?))).collect();
        // Each once, whatever says it twice: a halo over another is darker.
        let terminals: std::collections::BTreeSet<&String> = marks.terminals.iter().collect();
        self.terminals = terminals.into_iter().filter_map(|name| terminal_rect(drawing, index, name)).collect();
        self.of = Some((generation, marks.clone()));
    }

    /// Paints them over the nodes, those of a node hidden left out: `offset_of` says where one goes while it moves. A structure is only
    /// outlined, so that what it holds stays readable. `selected`: the terminals selected, and the colour of the selection, whose ring
    /// alone is lost on a halo.
    pub(crate) fn paint(
        &self,
        painter: &egui::Painter,
        zoom: f32,
        shown: &dyn Fn(usize) -> bool,
        offset_of: &dyn Fn(usize) -> Vec2,
        to_screen: &dyn Fn(Vec2) -> Pos2,
        (drawing, selected, select): (&Drawing, &std::collections::BTreeSet<usize>, Color32),
    ) {
        let Some((_, marks)) = &self.of else { return };
        let halo = |area: Rect, alpha: f32| {
            let area = Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2())).expand((3.0 * zoom).clamp(1.5, 6.0));
            let edge = Stroke::new((2.0 * zoom).clamp(2.0, 4.0), marks.colour);
            painter.rect(area, 4.0, marks.colour.gamma_multiply(alpha), edge, egui::StrokeKind::Middle);
            area.expand(edge.width)
        };
        for (at, area) in self.nodes.iter().filter(|(at, _)| shown(*at)) {
            let is_structure = drawing.placed.get(*at).is_some_and(|node| !node.holds.is_empty());
            halo(area.translate(offset_of(*at)), if is_structure { 0.0 } else { 0.25 });
        }
        for (hint, area) in &self.terminals {
            let around = halo(*area, 0.3);
            if selected.contains(hint) {
                painter.rect_stroke(around, 5.0, Stroke::new(2.0, select), egui::StrokeKind::Middle);
            }
        }
    }
}

/// The point of a terminal of the frame of the function and its name beside it, in units.
fn terminal_rect(drawing: &Drawing, index: &Index, name: &str) -> Option<(usize, Rect)> {
    let Hit::Terminal(hint) = index.terminal(name)? else { return None };
    let point = select::hint_rect(drawing.hints.get(hint)?).center();
    let (_, caption) = name.split_once(' ')?;
    let names = signature::frame_texts(drawing).filter(|(text, area)| text == caption && signature::is_on_row(*area, point));
    // An input and an output of one name can share a row: the nearest.
    let label = names.map(|(_, area)| area).min_by(|a, b| a.distance_to_pos(point).total_cmp(&b.distance_to_pos(point)));
    let own = Rect::from_center_size(point, Vec2::splat(6.0));
    Some((hint, label.map_or(own, |label| label.union(own))))
}
