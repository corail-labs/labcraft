//! The ghost of a function dragged from the panel `Palette` (notation 2.5, "The ghost of an insertion"): its block as
//! `functions.block` draws it, translucent and outlined dashed in `select.stroke`, centred under the pointer and on the
//! grid, where the drop puts the node. Over a wire it can take, the block as `functions.block` draws it once the wire
//! goes into it, the required inputs it leaves unwired holes, and the two terminals the insertion uses ringed in
//! `select.stroke`. Until the host has the block, a dashed box.

use egui::{Pos2, Rect, Vec2};
use labcraft_diagram::{Drawing, style};

use crate::insertion::{Entry, Wanted};
use crate::paint::Painted;
use crate::pixels::Scale;
use crate::quick::Dragged;
use crate::{GHOST, Theme, wiring};

/// How opaque the block of the ghost is *(proposed)*: what the drop adds shows, and what is under it too.
const OPACITY: f32 = 0.5;
/// A ring stands this many points outside the dot of its terminal *(proposed)*: it hugs it.
const RING_GAP: f32 = 2.5;

/// The radius of a ring that hugs a terminal at `zoom`: that of its dot, and a little more.
pub(crate) fn ring_radius(zoom: f32) -> f32 {
    style::terminal() as f32 / 200.0 * zoom + RING_GAP
}

/// What the ghost of `entry` shows over a wire of the value `wanted`: the input and the output that `node.add` with `into`
/// uses, the first that takes the value and the first that gives it back (commands.md 9.2), as the catalog judges them,
/// each by its position in the signature, as `functions.block` gives their terminals.
fn insertion(dragged: &Dragged, entry: &Entry, wanted: &Wanted) -> (Option<usize>, Option<usize>) {
    let taken = Wanted { from_output: true, ..wanted.clone() };
    let given = Wanted { from_output: false, ..wanted.clone() };
    (dragged.catalog.fits(entry, &taken), dragged.catalog.fits(entry, &given))
}

/// The size of the ghost of `dragged`, in units: its block, or the box of the frames before it comes.
pub(crate) fn size(dragged: &Dragged) -> Vec2 {
    call_size(dragged.block.get().map(|block| &block.drawing))
}

/// The size of the node of a call drawn alone (`functions.block`), in units; with none, the box of a ghost before its
/// block comes.
pub fn call_size(block: Option<&Drawing>) -> Vec2 {
    block.and_then(node_box).map_or(Vec2::new(GHOST.0, GHOST.1), |area| area.size())
}

/// The size of the block of a primitive, in units: `top 1` and `left 3`, as `libs/core` writes most of them, a side one
/// place longer than its places, [`labcraft_diagram::PLACE_PITCH`] apart (spec 11.2, notation 3.2): what a cell of the
/// grid of the `Palette` holds until its drawing comes (ide.md 4).
pub fn primitive_size() -> Vec2 {
    let pitch = labcraft_diagram::PLACE_PITCH as f32 / 100.0;
    Vec2::new(2.0 * pitch, 4.0 * pitch)
}

/// A call drawn alone (`functions.block`), painted as the canvas paints it at `zoom`, the corner of its node at
/// `corner` on the screen: the ghost of a drag, and each cell of the grid of the `Palette` (ide.md 4).
pub fn paint_call(painter: &egui::Painter, ctx: &egui::Context, theme: Theme, zoom: f32, corner: Pos2, block: &Drawing) {
    let Some(area) = node_box(block) else { return };
    let origin = corner - area.min.to_vec2() * zoom;
    style::scope(&block.style, || {
        for group in &block.groups {
            Painted::of(ctx, block, &group.shapes, theme, &Scale::plain(zoom)).paint(painter, origin, 1.0, zoom, true);
        }
    });
}

/// The box of the node of `block`, in units of the block.
pub(crate) fn node_box(block: &Drawing) -> Option<Rect> {
    let placed = block.placed.first()?;
    let units = |value: i64| value as f32 / 100.0;
    Some(Rect::from_min_size(Pos2::new(units(placed.x), units(placed.y)), Vec2::new(units(placed.width), units(placed.height))))
}

/// Paints the ghost of `dragged`, the corner of its node at `corner` on the screen, at `zoom`; `wanted`: the value of the
/// wire it would go into. Returns the tooltip it asks for: the name of the function when its block has an icon, which
/// otherwise shows under the block.
pub(crate) fn paint(
    painter: &egui::Painter,
    ctx: &egui::Context,
    theme: Theme,
    zoom: f32,
    corner: Pos2,
    dragged: &Dragged,
    wanted: Option<&Wanted>,
) -> Option<String> {
    let entry = dragged.catalog.entries.get(dragged.entry)?;
    let select = theme.color("select.stroke");
    let stroke = egui::Stroke::new(2.0, select);
    let dashed_box = |area: Rect| {
        painter.add(egui::Shape::dashed_line(
            &[area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom(), area.left_top()],
            stroke,
            6.0,
            4.0,
        ));
    };
    let font = egui::FontId::proportional((12.0 * zoom).clamp(9.0, 18.0));
    let Some(call) = dragged.block.get() else {
        // The frames before the block comes: a box of the size of a small node, with what it calls.
        let ghost = Rect::from_min_size(corner, Vec2::new(GHOST.0, GHOST.1) * zoom);
        dashed_box(ghost);
        painter.text(ghost.center(), egui::Align2::CENTER_CENTER, &entry.call, font, select);
        return None;
    };
    // Over a wire, the block once the wire goes into the input that takes it, and its holes; else the block alone.
    let (input, output) = wanted.map_or((None, None), |wanted| insertion(dragged, entry, wanted));
    let inserted = input.and_then(|input| call.into.get(input)?.as_ref());
    let (block, holes) = inserted.map_or((&call.drawing, &[][..]), |inserted| (&inserted.drawing, inserted.holes.as_slice()));
    let area = node_box(block)?;
    // The corner of the block's drawing on the screen.
    let origin = corner - area.min.to_vec2() * zoom;
    let mut faded = painter.clone();
    faded.multiply_opacity(OPACITY);
    paint_call(&faded, ctx, theme, zoom, corner, block);
    let radius = style::scope(&block.style, || {
        // The holes, whole: what the drop leaves to do.
        Painted::of(ctx, block, holes, theme, &Scale::plain(zoom)).paint(painter, origin, 1.0, zoom, true);
        ring_radius(zoom)
    });
    dashed_box(Rect::from_min_max(origin + area.min.to_vec2() * zoom, origin + area.max.to_vec2() * zoom));
    let input = input.and_then(|input| *call.inputs.get(input)?);
    let output = output.and_then(|output| call.outputs.get(output).copied());
    for port in [input, output].into_iter().flatten().filter_map(|port| block.ports.get(port)) {
        painter.circle_stroke(origin + wiring::centre(port).to_vec2() * zoom, radius, egui::Stroke::new(1.0, select));
    }
    if !block.icons.is_empty() {
        return Some(entry.call.clone());
    }
    let under = origin + Vec2::new(area.center().x, area.max.y + 4.0) * zoom;
    painter.text(under, egui::Align2::CENTER_TOP, &entry.call, font, select);
    None
}
