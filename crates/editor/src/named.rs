//! A call drawn alone (`functions.block`) with a wire and a name at each of its terminals, as the help of a node shows it
//! (ide.md 4). The block is that of the drawing, painted as the canvas paints it, and each wire has the style that the drawing gives
//! its terminal: what is worked out here is where the names go.
//!
//! The names are in two columns, the inputs on the left and the outputs on the right, a row each, in the order of their
//! terminals. A terminal of the top or of the bottom side has its row over or under the block, so that no wire crosses it.

use std::sync::Arc;

use egui::{Color32, FontId, Galley, Pos2, Rect, Vec2};
use labcraft_diagram::{Drawing, Holds, Port, Shape, style};

use crate::ghost::{node_box, paint_call};
use crate::paint::Painted;
use crate::pixels::Scale;
use crate::{Theme, fonts, wiring};

/// The most times its size on the canvas that the block is drawn: two places of a side are then a row apart.
const ZOOM: f32 = 2.0;
/// The least that long names bring it down to, before they are cut: two places are still a row apart.
const NAMES_ZOOM: f32 = 1.75;
/// The least, for a block wider than the panel.
const LEAST_ZOOM: f32 = 0.05;
/// The height of a row, and the size of its text, in points.
const ROW: f32 = 14.0;
const TEXT: f32 = 11.0;
/// Between a wire and its name, the length of a wire, and what a wire that bends adds to it, in points.
const GAP: f32 = 5.0;
const WIRE: f32 = 16.0;
const BEND: f32 = 4.0;
/// The room that a column of names keeps beside a wide block.
const LEAST_NAMES: f32 = 40.0;

/// Where a terminal is on its block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

impl Side {
    /// On the left or the right, beside the names.
    fn is_beside(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

/// A terminal and its row: heights and widths in points, from the top left corner of the block.
struct Row<'a> {
    port: &'a Port,
    side: Side,
    at: Pos2,
    y: f32,
}

/// A name, where it is drawn in the room taken.
struct Name {
    /// The name in full, and whether it is that of an input.
    of: (String, bool),
    corner: Vec2,
    galley: Arc<Galley>,
}

/// A call laid out in a width, ready to be painted.
pub struct NamedCall<'a> {
    drawing: &'a Drawing,
    /// Its block, in units.
    block: Rect,
    zoom: f32,
    /// The top left corner of the block, and the room taken.
    corner: Vec2,
    size: Vec2,
    names: Vec<Name>,
    wires: Vec<Shape>,
}

/// The points of a wire, in hundredths of a unit.
#[cfg(test)]
type Points = Vec<(i64, i64)>;

impl<'a> NamedCall<'a> {
    /// Lays `drawing`, a call alone, out in `width` points: none when it has no block.
    pub fn new(ctx: &egui::Context, theme: Theme, drawing: &'a Drawing, width: f32) -> Option<NamedCall<'a>> {
        let block = node_box(drawing)?;
        let ports = || drawing.ports.iter().filter(|port| port.placed == Some(0) && !port.order && !port.latent);
        let on_left = |port: &Port| match side_of(port, block) {
            Side::Left => true,
            Side::Right => false,
            Side::Top | Side::Bottom => port.input,
        };
        // What the drawing has beyond its block on each side: a constant that the call always shows, a dot.
        let [from, to] = labcraft_diagram::drawn_area(drawing).map(wiring::unit);
        let whole = Rect::from_two_pos(from, to).union(block);
        let widest = |left: bool| {
            let names = ports().filter(|port| on_left(port) == left);
            names.map(|port| name(ctx, theme, port, f32::INFINITY).size().x).reduce(f32::max)
        };
        // What each column of names needs, none for one with no terminal.
        let needs = [widest(true), widest(false)];
        let fits = |most: f32, bends: usize| {
            let beside: f32 = needs.iter().flatten().map(|need| WIRE + GAP + need.min(most)).sum();
            (width - beside - BEND * bends as f32) / whole.width().max(1.0)
        };
        // Where two places are a row apart no wire bends; below, each can.
        let zoom = fits(LEAST_NAMES, ports().count()).min(fits(f32::INFINITY, 0).max(NAMES_ZOOM)).clamp(LEAST_ZOOM, ZOOM);

        let mut columns = [true, false].map(|left| rows(ports().filter(|port| on_left(port) == left), block, zoom, left));
        // The wires that go down and those that go up bend at the same places.
        let bends = |rows: &[Row<'_>]| {
            let above = rows.iter().filter(|row| bent(row) && row.y < row.at.y).count();
            above.max(rows.iter().filter(|row| bent(row)).count() - above) as f32
        };
        let wire = columns.each_ref().map(|rows| if rows.is_empty() { 0.0 } else { WIRE + BEND * bends(rows) });
        let gap = columns.each_ref().map(|rows| if rows.is_empty() { 0.0 } else { GAP });
        // The names take the room that is left: each column what it needs, or its half and what the other leaves.
        let room = (width - whole.width() * zoom - wire.iter().sum::<f32>() - gap.iter().sum::<f32>()).max(0.0);
        let [left, right] = needs.map(Option::unwrap_or_default);
        let taken = [left.min((room - right).max(room / 2.0)), right.min((room - left).max(room / 2.0))];

        let total = taken.iter().sum::<f32>() + gap.iter().sum::<f32>() + wire.iter().sum::<f32>() + whole.width() * zoom;
        let names_end = ((width - total) / 2.0).max(0.0) + taken[0];
        // From the block, in points, to the room taken.
        let top = columns.iter().flatten().map(|row| row.y - ROW / 2.0).fold((whole.top() - block.top()) * zoom, f32::min);
        let bottom = columns.iter().flatten().map(|row| row.y + ROW / 2.0).fold((whole.bottom() - block.top()) * zoom, f32::max);
        let corner = Vec2::new(names_end + gap[0] + wire[0] + (block.left() - whole.left()) * zoom, -top);
        let names_start = corner.x + (whole.right() - block.left()) * zoom + wire[1] + gap[1];

        let mut names = Vec::new();
        let mut wires = Vec::new();
        for (rows, left) in columns.iter_mut().zip([true, false]) {
            let most = if left { taken[0] } else { taken[1] };
            // Where the wires of this column start, and where those that bend do it, nearest the block first.
            let outer = if left { names_end + gap[0] } else { names_start - gap[1] } - corner.x;
            let inner = if left { (whole.left() - block.left()) * zoom } else { (whole.right() - block.left()) * zoom };
            let away = if left { -1.0 } else { 1.0 };
            let above = rows.iter().filter(|row| bent(row) && row.y < row.at.y).count();
            let (mut from_top, mut to_bottom) = (0, rows.iter().filter(|row| bent(row)).count() - above);
            for row in rows.iter() {
                let galley = name(ctx, theme, row.port, most);
                let x = if left { names_end - galley.size().x } else { names_start };
                names.push(Name {
                    of: (row.port.caption.clone(), row.port.input),
                    corner: Vec2::new(x, corner.y + row.y - galley.size().y / 2.0),
                    galley,
                });
                // The constant that the call always shows stands where its wire would.
                if matches!(row.port.holds, Holds::Constant(_)) {
                    continue;
                }
                let mut points = vec![Pos2::new(outer, row.y)];
                if !row.side.is_beside() {
                    points.push(Pos2::new(row.at.x, row.y));
                } else if bent(row) {
                    let nth = if row.y < row.at.y {
                        from_top += 1;
                        from_top
                    } else {
                        to_bottom -= 1;
                        to_bottom + 1
                    };
                    let x = inner + away * (WIRE / 2.0 + BEND * (nth - 1) as f32);
                    points.extend([Pos2::new(x, row.y), Pos2::new(x, row.at.y)]);
                }
                points.push(row.at);
                // The marks of a wire follow the flow.
                if !row.port.input {
                    points.reverse();
                }
                let points = points.into_iter().map(|at| wiring::hundredths(block.min + at.to_vec2() / zoom)).collect();
                wires.push(Shape::Wire { points, style: row.port.style });
            }
        }
        Some(NamedCall { drawing, block, zoom, corner, size: Vec2::new(width, bottom - top), names, wires })
    }

    /// The room that it takes: the width given, and its height.
    pub fn size(&self) -> Vec2 {
        self.size
    }

    /// Its names and where they are in the room taken, and the points of its wires in the drawing.
    #[cfg(test)]
    pub(crate) fn parts(&self) -> (Vec<(String, Rect)>, Vec<Points>) {
        let wires = self.wires.iter().filter_map(|shape| match shape {
            Shape::Wire { points, .. } => Some(points.clone()),
            _ => None,
        });
        let names = self.names.iter().map(|name| (name.galley.text().to_owned(), Rect::from_min_size(name.corner.to_pos2(), name.galley.size())));
        (names.collect(), wires.collect())
    }

    /// Where a point of the drawing is in the room taken.
    #[cfg(test)]
    pub(crate) fn place_of(&self, point: (i64, i64)) -> Pos2 {
        self.corner.to_pos2() + (wiring::unit(point) - self.block.min) * self.zoom
    }

    /// Paints it, its top left corner at `at` on the screen; the name of the terminal `marked`, an input or not, on the ground `ground`.
    pub fn paint(&self, painter: &egui::Painter, theme: Theme, at: Pos2, marked: Option<(&str, bool)>, ground: Color32) {
        let corner = at + self.corner;
        style::scope(&self.drawing.style, || {
            let wires = Painted::of(painter.ctx(), self.drawing, &self.wires, theme, &Scale::plain(self.zoom));
            wires.paint(painter, corner - self.block.min.to_vec2() * self.zoom, 1.0, self.zoom, true);
        });
        paint_call(painter, painter.ctx(), theme, self.zoom, corner, self.drawing);
        for name in &self.names {
            if marked.is_some_and(|(terminal, input)| name.of.0 == terminal && name.of.1 == input) {
                painter.rect_filled(Rect::from_min_size(at + name.corner, name.galley.size()).expand2(Vec2::new(3.0, 0.0)), 3.0, ground);
            }
            painter.galley(at + name.corner, Arc::clone(&name.galley), Color32::PLACEHOLDER);
        }
    }
}

/// The side of `block` nearest the terminal.
fn side_of(port: &Port, block: Rect) -> Side {
    let Pos2 { x, y } = wiring::centre(port);
    let sides = [
        (Side::Left, (x - block.left()).abs()),
        (Side::Right, (x - block.right()).abs()),
        (Side::Top, (y - block.top()).abs()),
        (Side::Bottom, (y - block.bottom()).abs()),
    ];
    sides.into_iter().min_by(|(_, a), (_, b)| a.total_cmp(b)).map_or(Side::Left, |(side, _)| side)
}

/// Whether the wire of a terminal of the left or the right side has to change height.
fn bent(row: &Row<'_>) -> bool {
    row.side.is_beside() && (row.y - row.at.y).abs() > 0.5
}

/// The rows of a column, from the top: those of the terminals of the top side, of the side of the column, of the bottom side. The
/// terminal of the top or the bottom side farthest from the column has the row farthest from the block, so that no two
/// wires cross.
fn rows<'a>(ports: impl Iterator<Item = &'a Port>, block: Rect, zoom: f32, left: bool) -> Vec<Row<'a>> {
    let mut rows: Vec<Row<'a>> = ports
        .map(|port| {
            let at = (wiring::centre(port) - block.min) * zoom;
            Row { port, side: side_of(port, block), at: at.to_pos2(), y: at.y }
        })
        .collect();
    let far = |row: &Row<'_>| if left { row.at.x } else { -row.at.x };
    rows.sort_by(|a, b| {
        let rank = |row: &Row<'_>| match row.side {
            Side::Top => 0,
            Side::Left | Side::Right => 1,
            Side::Bottom => 2,
        };
        let within = match a.side {
            Side::Top => far(b).total_cmp(&far(a)),
            Side::Left | Side::Right => a.at.y.total_cmp(&b.at.y),
            Side::Bottom => far(a).total_cmp(&far(b)),
        };
        rank(a).cmp(&rank(b)).then(within)
    });
    let height = block.height() * zoom;
    // At the height of its terminal, but a row at least under the one before; then all of them back around their terminals.
    let mut last = f32::NEG_INFINITY;
    let mut pushed = 0.0;
    let count = rows.iter().filter(|row| row.side.is_beside()).count();
    for row in rows.iter_mut().filter(|row| row.side.is_beside()) {
        row.y = row.at.y.max(last + ROW);
        last = row.y;
        pushed += row.y - row.at.y;
    }
    let back = if count == 0 { 0.0 } else { pushed / count as f32 };
    let (mut first, mut end) = (0.0_f32, height);
    for row in rows.iter_mut().filter(|row| row.side.is_beside()) {
        row.y -= back;
        (first, end) = (first.min(row.y - ROW / 2.0), end.max(row.y + ROW / 2.0));
    }
    for (nth, row) in rows.iter_mut().filter(|row| row.side == Side::Top).rev().enumerate() {
        row.y = first - ROW * (nth as f32 + 0.75);
    }
    for (nth, row) in rows.iter_mut().filter(|row| row.side == Side::Bottom).enumerate() {
        row.y = end + ROW * (nth as f32 + 0.75);
    }
    rows
}

/// The name of a terminal, cut at `most` points: muted for an input that the call can leave out.
fn name(ctx: &egui::Context, theme: Theme, port: &Port, most: f32) -> Arc<Galley> {
    let family = if fonts::has_family(ctx) { fonts::family() } else { egui::FontFamily::Monospace };
    let token = if matches!(port.holds, Holds::Default(_)) { "ink.muted" } else { "band.text" };
    let mut job = egui::text::LayoutJob::simple_singleline(port.caption.clone(), FontId::new(TEXT, family), theme.color(token));
    job.wrap = egui::text::TextWrapping::truncate_at_width(most);
    ctx.fonts_mut(|fonts| fonts.layout_job(job))
}
