//! Where a structure stands once its nodes are in it (commands.md 9.6): nothing moves on the screen, so the drawing of the
//! text written is asked where the first node is, and the structure, or what it holds, moves until it is where it was. With a
//! corner and a size given, the frame also grows until it holds them.

use std::collections::HashSet;

use labcraft_graph::{Id, LayoutKind, NodeRef};

use crate::add::in_range;
use crate::layout::{Designation, up_to_grid};
use crate::model::Edit;
use crate::{EditError, Edited, FrameDrawn, Judge, Point};

/// How many drawings the search may ask for: its header can depend on where it stands (a frame that grows up), so that each
/// drawing says what the one before lacks; two settle an ordinary one.
const DRAWINGS: usize = 8;

/// A new structure, its `node … at` entry written.
pub(crate) struct Settled {
    pub named: Designation,
    /// The first of its nodes, and where it stood in the frame of the structure; none without one.
    pub first: Option<(Designation, Point)>,
}

impl Settled {
    /// How far the first node is from where it was, in the drawing of `text`; none when there is none, or no drawing.
    fn away(&self, edit: &Edit, judge: &dyn Judge, text: &str) -> Option<Point> {
        let (node, wanted) = self.first?;
        let [outer, inner] = lines_of(edit, text, [self.named, node])?;
        let places = judge.places(&edit.path, text);
        let outer = places.iter().find(|place| place.line == outer)?;
        let inner = places.iter().find(|place| place.line == inner)?;
        let now = Point { x: inner.absolute.x - outer.absolute.x + outer.at.x, y: inner.absolute.y - outer.absolute.y + outer.at.y };
        Some(Point { x: wanted.x - now.x, y: wanted.y - now.y })
    }

    /// The structure moves, from `at`: its place is that of its nodes.
    pub fn by_the_structure(&self, edit: &mut Edit, judge: &dyn Judge, mut at: Point) -> Result<(), EditError> {
        for _ in 0..DRAWINGS / 2 {
            let text = edit.render()?;
            let Some(by) = self.away(edit, judge, &text).filter(|by| *by != Point::ZERO) else { break };
            at = at.plus(by);
            in_range(at, "nodes")?;
            set_entry(edit, self.named, at)?;
        }
        Ok(())
    }

    /// The structure stays at `at` and the entries counted in it (`held`) move. A corner too low or too far right for the
    /// frame to hold its nodes goes up and to the left, on the grid, and `size` grows by as much, so that its other corner
    /// stays.
    pub fn by_the_nodes(
        &self,
        edit: &mut Edit,
        judge: &dyn Judge,
        (mut at, mut size): (Point, Option<Point>),
        held: &HashSet<Id>,
        edited: &mut Edited,
    ) -> Result<(), EditError> {
        for _ in 0..DRAWINGS {
            let text = edit.render()?;
            let Some(by) = self.away(edit, judge, &text) else { break };
            if by != Point::ZERO {
                shift_entries(edit, held, by)?;
                continue;
            }
            let short = frame_of(edit, judge, &text, self.named).map_or(Point::ZERO, |frame| frame.short);
            let by = Point { x: up_to_grid(short.x), y: up_to_grid(short.y) };
            if by == Point::ZERO {
                break;
            }
            at = Point { x: at.x - by.x, y: at.y - by.y };
            in_range(at, "at")?;
            set_entry(edit, self.named, at)?;
            shift_entries(edit, held, by)?;
            size = size.map(|size| size.plus(by));
        }
        edited.points.insert("at", at);
        size.map_or(Ok(()), |size| put_size(edit, judge, self.named, size, edited))
    }
}

/// The `frame … size` entry of a new structure: the size given, or on the grid the least that holds what it holds.
pub(crate) fn put_size(edit: &mut Edit, judge: &dyn Judge, named: Designation, size: Point, edited: &mut Edited) -> Result<(), EditError> {
    let text = edit.render()?;
    let grown = |asked: i64, least: i64| if asked < least { up_to_grid(least) } else { asked };
    let size = match frame_of(edit, judge, &text, named).map(|frame| frame.least) {
        Some(least) => Point { x: grown(size.x, least.x), y: grown(size.y, least.y) },
        None => size,
    };
    in_range(size, "size")?;
    let node = NodeRef { id: edit.id(), is_label: named.is_label, name: named.name };
    crate::layout::put_size(edit, Some(node), size, None);
    edited.points.insert("size", size);
    Ok(())
}

/// The frame of the structure `named` in the drawing of `text`.
fn frame_of(edit: &Edit, judge: &dyn Judge, text: &str, named: Designation) -> Option<FrameDrawn> {
    let [line] = lines_of(edit, text, [named])?;
    judge.frames(&edit.path, text).into_iter().find(|frame| frame.structure.is_some() && frame.line == line)
}

/// The line of `text`, what `edit` writes now, where each of these nodes starts: what tells it in a drawing, which names a
/// node by the name of its line before its label, and two nodes of two arms alike. The text is canonical, one node a line.
fn lines_of<const N: usize>(edit: &Edit, text: &str, nodes: [Designation; N]) -> Option<[u32; N]> {
    let read = Edit::read(&edit.path, text, edit.limits()).ok()?;
    let index = crate::fragment::index(read.body_function().ok()?);
    let mut lines = [0; N];
    for (line, node) in lines.iter_mut().zip(nodes) {
        let name = read.names.find(edit.text(node.name))?;
        let [loc] = index.get(&(node.is_label, name))?.as_slice() else { return None };
        *line = *read.lines.get(loc)?;
    }
    Some(lines)
}

/// Moves by `by` the entries of these ids: the place of a node, the waypoints of a wire.
fn shift_entries(edit: &mut Edit, held: &HashSet<Id>, by: Point) -> Result<(), EditError> {
    let Some(mut layout) = edit.file.layout.take() else { return Ok(()) };
    let mut moved = Ok(());
    for item in layout.items.iter_mut().filter(|item| held.contains(&item.id)) {
        moved = moved.and_then(|()| crate::fragment::shift_entry(edit, item, by, "at"));
    }
    edit.file.layout = Some(layout);
    moved
}

/// Moves the entry of the node of this designation to `at`.
fn set_entry(edit: &mut Edit, named: Designation, at: Point) -> Result<(), EditError> {
    let x = crate::add::coordinate(edit, at.x);
    let y = crate::add::coordinate(edit, at.y);
    let Some(layout) = &mut edit.file.layout else { return Ok(()) };
    for item in &mut layout.items {
        if let LayoutKind::Node { node, at: Some(point), .. } = &mut item.kind
            && node.is_label == named.is_label
            && node.name == named.name
        {
            point.x = x;
            point.y = y;
        }
    }
    Ok(())
}
