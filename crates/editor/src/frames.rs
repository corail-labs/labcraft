//! The frame under a point (notation 2.6): where quick insertion, a drop from the panel `Palette` and a paste put what
//! they make, the body of the function or the arm shown of a structure, as `inside` and `arm` name it (commands.md 6.7).

use egui::Pos2;
use labcraft_diagram::Drawing;

use crate::select::{Index, Selection, hit_rect, inner_rect};
use crate::{Canvas, Shown, arms_shown};

/// The grid of a gesture (notation 2.4).
const GRID: f32 = 8.0;

/// A value that a frame sees, by its name, with its type as the language writes it (empty when `check` does not know it).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seen {
    pub name: String,
    pub ty: String,
}

/// A frame where something goes: the structure, as a command names it, and the arm of it by its patterns; neither for the
/// body of the function.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InFrame {
    pub inside: Option<String>,
    pub arm: Option<String>,
}

/// The frame of a body as a command names it, `inside` and `arm` (commands.md 6.7): none for a body of a structure that no
/// command names (commands.md 9.2).
pub(crate) fn in_frame_of(drawing: &Drawing, body: usize) -> Option<InFrame> {
    let found = drawing.bodies.get(body)?;
    let Some(owner) = found.owner else { return Some(InFrame::default()) };
    let structure = drawing.placed.get(owner).filter(|structure| !structure.name.is_empty())?;
    Some(InFrame { inside: Some(structure.name.clone()), arm: (!found.arm.is_empty()).then(|| found.arm.clone()) })
}

/// The deepest body of a structure, shown and kept by `keep`, whose area by `area_of` holds `unit`: the smallest of them.
fn deepest(
    drawing: &Drawing,
    index: &Index,
    visible: &dyn Fn(Option<usize>) -> bool,
    unit: Pos2,
    area_of: fn(&Drawing, usize) -> Option<egui::Rect>,
    keep: &dyn Fn(usize) -> bool,
) -> Option<usize> {
    (1..drawing.bodies.len())
        .filter_map(|body| area_of(drawing, body).filter(|area| area.contains(unit)).map(|area| (body, area.area())))
        .filter(|&(body, _)| index.body_shown(body, visible) && keep(body))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(body, _)| body)
}

/// The frame that nodes dragged would enter, with the pointer at `unit` (notation 2.4, "Moving nodes into another frame"):
/// the deepest body shown whose canvas holds it, the header and the edges of a structure being the frame around it, and
/// none that the nodes hold; by its body, and as a command names it (`labcraft_diagram::reframing` refuses a structure
/// that no command names). None when it is the frame of the nodes.
pub(crate) fn entered(
    drawing: &Drawing,
    index: &Index,
    nodes: &[usize],
    unit: Pos2,
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<(usize, InFrame)> {
    let own = nodes.first().and_then(|&node| drawing.placed.get(node)).map(|node| node.body)?;
    let held = |body: usize| {
        let mut at = body;
        for _ in 0..=drawing.bodies.len() {
            let Some(owner) = drawing.bodies.get(at).and_then(|found| found.owner) else { return false };
            if nodes.contains(&owner) {
                return true;
            }
            let Some(node) = drawing.placed.get(owner) else { return false };
            at = node.body;
        }
        false
    };
    let body = deepest(drawing, index, visible, unit, inner_rect, &|body| !held(body)).unwrap_or(0);
    (body != own).then(|| (body, in_frame_of(drawing, body).unwrap_or_default()))
}

impl Canvas {
    /// The frame shown under `unit`, a point of the canvas in units, and that point in units of that frame on the grid of
    /// 8: the deepest body that shows there, the arm shown of a structure in tabs. The body of the function when the point
    /// is in no structure, or in one that a command cannot name.
    pub(crate) fn frame_under(&self, drawing: &Drawing, visible: &dyn Fn(Option<usize>) -> bool, unit: Pos2) -> (InFrame, (i64, i64)) {
        let (frame, at, _) = self.frame_body(drawing, visible, unit);
        (frame, at)
    }

    /// [`Canvas::frame_under`], and the body of that frame by its index in the drawing.
    pub(crate) fn frame_body(&self, drawing: &Drawing, visible: &dyn Fn(Option<usize>) -> bool, unit: Pos2) -> (InFrame, (i64, i64), usize) {
        let (body, frame) = deepest(drawing, &self.index, visible, unit, hit_rect, &|_| true)
            .and_then(|body| in_frame_of(drawing, body).map(|frame| (body, frame)))
            .unwrap_or_default();
        (frame, snapped(drawing, body, unit), body)
    }

    /// [`Canvas::frame_body`] for a node that reads a value of the frame `body`: that frame when the point is past its edge,
    /// where nothing sees the value.
    pub(crate) fn frame_seeing(
        &self,
        drawing: &Drawing,
        visible: &dyn Fn(Option<usize>) -> bool,
        unit: Pos2,
        body: usize,
    ) -> (InFrame, (i64, i64), usize) {
        let found = self.frame_body(drawing, visible, unit);
        if drawing.body_within(found.2, body) {
            return found;
        }
        match in_frame_of(drawing, body) {
            Some(frame) => (frame, snapped(drawing, body, unit), body),
            None => found,
        }
    }

    /// [`Canvas::frame_body`] for a node that gives its value to an input of the frame `body`, which sees only its own frame and
    /// those around it: that frame when the point is in a structure beside the input, and no place then, as the point is not
    /// in it.
    pub(crate) fn frame_seen_from(
        &self,
        drawing: &Drawing,
        visible: &dyn Fn(Option<usize>) -> bool,
        unit: Pos2,
        body: usize,
    ) -> (InFrame, Option<(i64, i64)>, usize) {
        let (frame, at, found) = self.frame_body(drawing, visible, unit);
        if drawing.body_within(body, found) {
            return (frame, Some(at), found);
        }
        match in_frame_of(drawing, body) {
            Some(own) => (own, None, body),
            None => (frame, Some(at), found),
        }
    }

    /// The values that a structure around the nodes of `selection` could look at or go over, with their types (notation
    /// 2.6): those that their frame sees; the values that those nodes read come first, then the others in the order of the
    /// drawing; none that the nodes make. Each value once.
    pub fn values_seen(&self, selection: &Selection) -> Vec<Seen> {
        let Some(drawing) = self.drawing.as_ref() else { return Vec::new() };
        let selected = self.index.find(drawing, selection).nodes;
        let body = selected.first().and_then(|placed| drawing.placed.get(*placed)).map_or(0, |node| node.body);
        seen_by(drawing, body, &selected)
    }

    /// The sources that an `events` made there could wait on (spec 6.5, notation 2.6): the controls of the panel and the
    /// element parameters of the function, then the notifiers among `seen`, which [`Canvas::values_seen`] gives.
    pub fn sources_offered(&self, seen: &[Seen]) -> Vec<String> {
        self.drawing.as_ref().map(|drawing| crate::sources::names(crate::sources::offered(drawing, seen, &[]))).unwrap_or_default()
    }

    /// A point of the canvas, in units, on the screen.
    pub(crate) fn screen_of(&self, unit: Pos2) -> Pos2 {
        self.rect.min + (unit.to_vec2() - self.viewport.origin) * self.viewport.zoom
    }

    /// A point of the screen as a point of the canvas, in units.
    pub(crate) fn unit_at(&self, screen: Pos2) -> Pos2 {
        (self.viewport.origin + (screen - self.rect.min) / self.viewport.zoom).to_pos2()
    }
}

/// The values that the frame of `body` sees, with their types, for [`Canvas::values_seen`]: those that the nodes `selected`
/// read come first, then the others in the order of the drawing; none that those nodes make. Each value once.
pub(crate) fn seen_by(drawing: &Drawing, body: usize, selected: &std::collections::BTreeSet<usize>) -> Vec<Seen> {
    seen_but(drawing, body, selected, selected)
}

/// [`seen_by`], without what the nodes `but` make.
pub(crate) fn seen_but(
    drawing: &Drawing,
    body: usize,
    selected: &std::collections::BTreeSet<usize>,
    but: &std::collections::BTreeSet<usize>,
) -> Vec<Seen> {
    // The body and those around it, which it sees; not the outputs of the structures that hold it, which it would
    // read from inside.
    let mut seen_bodies = vec![body];
    let mut owners = Vec::new();
    let mut at = body;
    while let Some(owner) = drawing.bodies.get(at).and_then(|found| found.owner)
        && let Some(node) = drawing.placed.get(owner)
        && !seen_bodies.contains(&node.body)
    {
        owners.push(owner);
        seen_bodies.push(node.body);
        at = node.body;
    }
    let inside = |placed: Option<usize>| placed.is_some_and(|placed| selected.contains(&placed));
    let mut first: Vec<Seen> = Vec::new();
    let mut rest: Vec<Seen> = Vec::new();
    let read: std::collections::HashSet<&str> =
        drawing.ports.iter().filter(|port| port.input && inside(port.placed)).map(|port| port.value.as_str()).collect();
    // How far out each body is, from the one that looks; a name is that of the innermost body that gives it (R-3), whatever
    // the node that does.
    let depth: std::collections::HashMap<usize, usize> = seen_bodies.iter().enumerate().map(|(depth, &body)| (body, depth)).collect();
    let gives = |port: &labcraft_diagram::Port| {
        let plain = !port.name.is_empty() && !port.name.contains(['.', ' ']) && port.name != "_";
        depth.get(&port.body).copied().filter(|_| plain && !port.input)
    };
    let mut nearest: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
    for port in &drawing.ports {
        if let Some(depth) = gives(port) {
            let known = nearest.entry(port.name.as_str()).or_insert(depth);
            *known = depth.min(*known);
        }
    }
    let mut listed: std::collections::HashSet<&str> = std::collections::HashSet::new();
    for port in &drawing.ports {
        let hidden = gives(port).is_none_or(|depth| nearest.get(port.name.as_str()) != Some(&depth));
        if hidden
            || port.placed.is_some_and(|placed| but.contains(&placed))
            || port.placed.is_some_and(|placed| owners.contains(&placed) && drawing.placed.get(placed).is_some_and(|node| node.body == port.body))
        {
            continue;
        }
        if !listed.insert(port.name.as_str()) {
            continue;
        }
        let ty = port.ty.and_then(|ty| drawing.types.get(ty)).cloned().unwrap_or_default();
        let value = Seen { name: port.name.clone(), ty };
        if read.contains(&port.name.as_str()) { first.push(value) } else { rest.push(value) }
    }
    first.extend(rest);
    first
}

impl Canvas {
    /// Where on the screen a list about the nodes selected opens: below the box around them. None when none shows.
    pub fn selection_screen(&self, selection: &Selection) -> Option<Pos2> {
        let drawing = self.drawing.as_ref()?;
        let area = crate::select::focus_rect(drawing, &self.index.find(drawing, selection))?;
        Some(self.screen_of(area.left_bottom()))
    }

    /// Where on the screen the list of the units of `node` opens, a `core.with_unit` or a `core.unitless` that quick
    /// insertion added (notation 2.7): below its block. None while the drawing does not hold it yet.
    pub fn unit_list_at(&self, node: &str) -> Option<Pos2> {
        self.unit_node(node)?;
        self.selection_screen(&Selection { nodes: vec![node.to_owned()], ..Selection::default() })
    }

    /// Whether the drawing holds `node`, a `core.with_unit` or a `core.unitless`, with its unit written: one that quick
    /// insertion added from a wire that gave it its unit, whose list of the units does not open (notation 2.7, #833).
    pub fn unit_written(&self, node: &str) -> bool {
        self.unit_node(node).is_some_and(|placed| placed.unit_written)
    }

    /// `node` in the drawing, when it is a `core.with_unit` or a `core.unitless`.
    fn unit_node(&self, node: &str) -> Option<&labcraft_diagram::Placed> {
        self.drawing.as_ref()?.placed.iter().find(|placed| placed.name == node && placed.unit_glyph)
    }

    /// [`Canvas::frame_under`] a point of the screen, when the canvas holds a drawing.
    pub fn frame_at(&self, shown: &Shown, screen: Pos2) -> Option<(InFrame, (i64, i64))> {
        let drawing = self.drawing.as_ref()?;
        let unit = self.unit_at(screen);
        let arms = arms_shown(drawing, shown);
        let visible = |within: Option<usize>| within.is_none_or(|arm| arms.get(arm).copied().unwrap_or(false));
        Some(self.frame_under(drawing, &visible, unit))
    }
}

/// A point of the canvas, in units, as a `node … at` of the frame of `body`: from the origin of its body, on the grid.
pub(crate) fn snapped(drawing: &Drawing, body: usize, unit: Pos2) -> (i64, i64) {
    let origin = drawing.bodies.get(body).map_or((0, 0), |found| found.origin);
    let snap = |value: f32| ((value / GRID).round() * GRID) as i64;
    (snap(unit.x - origin.0 as f32 / 100.0), snap(unit.y - origin.1 as f32 / 100.0))
}
