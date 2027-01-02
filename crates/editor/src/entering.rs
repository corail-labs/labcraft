//! A wire over the left edge of a structure (notation 2.6, "An outer value brought in"): the drop brings its value in, by a notch
//! (`wire.enter`) whether or not something there reads it yet, or for an array on a `for`, Alt up, by a clause (`structure.add_clause`).
//! Nothing is written before: the edge lights, and the square to come shows where the drop would put it.

use egui::{Pos2, Rect, Vec2};
use kit_i18n::tl;
use labcraft_diagram::{BranchOf, Drawing, Entrance, Notched, Placed, Port, Refusal, style};

use crate::edge::{PLACE, nearest_free_within};
use crate::moving::GRID;
use crate::{Theme, lit, wiring};

/// The left edge of a structure under a wire.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Entry {
    pub entrance: Entrance,
    /// The height that a new notch would take, from the origin of the frame, in units, and the middle of its square on the canvas.
    pub y: i64,
    pub at: Pos2,
    /// From the top of the edge, under the header and the tabs, down to its bottom, in units.
    span: (f32, f32),
    /// Whether it is that of a `for` and the value an array: a clause goes over it, unless Alt is down.
    pub each: bool,
}

/// What a drop there does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Does<'e> {
    Clause,
    Notch,
    /// Nothing: the value enters there, by the notch whose terminal outside is this port.
    Already(usize),
    Refused(&'e Refusal),
}

impl Entry {
    pub fn does(&self, alt: bool) -> Does<'_> {
        match (&self.entrance.refusal, &self.entrance.notch) {
            (Some(refusal), _) => Does::Refused(refusal),
            _ if self.each && !alt => Does::Clause,
            (None, Notched::Not) => Does::Notch,
            (None, Notched::Already(port)) => Does::Already(*port),
            (None, Notched::Refused(refusal)) => Does::Refused(refusal),
        }
    }

    /// Where the wire ends as it shows, in units: at the terminal outside of the square; none when nothing comes in there.
    pub fn end(&self, drawing: &Drawing) -> Option<Pos2> {
        match (&self.entrance.refusal, &self.entrance.notch) {
            (Some(_), _) => None,
            (None, Notched::Refused(_)) if !self.each => None,
            (None, Notched::Already(port)) if !self.each => drawing.ports.get(*port).map(wiring::centre),
            _ => Some(self.at - Vec2::new(terminal_at(), 0.0)),
        }
    }

    /// What is said beside the pointer; none for a value that has one way in.
    fn says(&self, alt: bool) -> Option<&'static str> {
        match self.does(alt) {
            Does::Clause => Some(tl!("Each element. Alt: the whole array")),
            Does::Notch if self.each => Some(tl!("The whole array")),
            _ => None,
        }
    }
}

/// From the middle of a square to its terminals, in units.
pub(crate) fn terminal_at() -> f32 {
    labcraft_diagram::crossing_terminal_at() as f32 / 100.0
}

/// The heights that a square can take on an edge from `top` down to `bottom`, on the grid, the lowest and the highest, and those of the
/// others, `taken`: in units, from the height `origin`. Half a place from the header and from the bottom, which goes down when no height is
/// free.
pub(crate) fn room((top, bottom): (i64, i64), taken: &[i64], origin: i64) -> ((i64, i64), Vec<i64>) {
    let (grid, half) = (GRID as i64, PLACE / 2);
    let low = ((top - origin).div_euclid(100) + half + grid - 1).div_euclid(grid) * grid;
    let high = (((bottom - origin).div_euclid(100) - half).div_euclid(grid) * grid).max(low);
    ((low, high), taken.iter().map(|y| crate::rerouting::unit(y - origin)).collect())
}

/// The one of `found` whose edge, at the place across that `edge` gives in hundredths, is within `reach` of `at`, both in units: the nearest, the
/// innermost of two at one place.
pub(crate) fn nearest_edge<'d, T>(
    found: impl Iterator<Item = (T, &'d Placed)>,
    edge: impl Fn(&Placed) -> i64,
    (at, reach): (Pos2, f32),
) -> Option<(T, &'d Placed)> {
    let away = |node: &Placed| (at.x - edge(node) as f32 / 100.0).abs();
    let near = |node: &Placed| away(node) <= reach && (node.y as f32 / 100.0..=(node.y + node.height) as f32 / 100.0).contains(&at.y);
    found.filter(|(_, node)| near(node)).min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)).then(a.width.cmp(&b.width)))
}

/// The left edge that a wire from `source` is over at `at`, within `reach`, both in units, among `entrances`: the nearest one shown, the
/// innermost of two at one place.
pub(crate) fn under(
    drawing: &Drawing,
    entrances: &[Entrance],
    source: &Port,
    (at, reach): (Pos2, f32),
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<Entry> {
    let shown = entrances.iter().filter(|entrance| visible(entrance.within));
    let found = shown.filter_map(|entrance| Some((entrance, drawing.placed.get(entrance.structure)?)));
    let (entrance, node) = nearest_edge(found, |node| node.x, (at, reach))?;
    let held = node.holds.first().and_then(|&body| drawing.bodies.get(body));
    let each = held.is_some_and(|body| body.each) && source.is_array();
    let (y, at, span) = square_to_come(node, entrance.edge, &entrance.taken, at.y);
    Some(Entry { entrance: entrance.clone(), y, at, span, each })
}

/// The square that a drop at the height `at`, in units, would make on the left edge `edge` of `node`, beside those at `taken`: its height from the
/// origin of the frame, its middle on the canvas, and the span of the edge that lights, above the round corner, all in units.
pub(crate) fn square_to_come(node: &Placed, edge: (i64, i64, i64), taken: &[i64], at: f32) -> (i64, Pos2, (f32, f32)) {
    let units = |value: i64| value as f32 / 100.0;
    let origin = node.corner().1;
    let (left, top, bottom) = edge;
    let (range, others) = room((top, bottom), taken, origin);
    let y = nearest_free_within((at - units(origin)).round() as i64, range, &others);
    (y, Pos2::new(units(left), units(origin) + y as f32), (units(top), units(bottom - style::radius())))
}

/// Paints what a drop on `entry` would do: the edge lit, and the square to come, full for a notch, with the chevrons of a clause; for a value that
/// enters there already, an outline around its square.
pub(crate) fn paint(
    painter: &egui::Painter,
    drawing: &Drawing,
    entry: &Entry,
    alt: bool,
    (theme, zoom): (Theme, f32),
    screen: &dyn Fn(Pos2) -> Pos2,
) -> Option<&'static str> {
    let does = entry.does(alt);
    if matches!(does, Does::Refused(_)) {
        return None;
    }
    let ink = theme.color("select.stroke");
    let line = |width: f32| egui::Stroke::new((width * zoom).max(1.0), ink);
    light_edge(painter, [entry.span.0, entry.span.1].map(|y| screen(Pos2::new(entry.at.x, y))), ink, zoom);
    if let Does::Already(port) = does {
        if let Some((area, radius)) = lit::around_a_square(drawing, port) {
            let area = Rect::from_min_max(screen(area.min), screen(area.max));
            painter.rect_stroke(area, radius * zoom, line(style::mark_width() as f32 / 100.0), egui::StrokeKind::Middle);
        }
        return None;
    }
    let sign: &[_] = if does == Does::Clause { &labcraft_diagram::CLAUSE_SIGN } else { &[] };
    paint_square(painter, screen(entry.at), sign, Side::Left, (theme, zoom));
    entry.says(alt)
}

/// The edge that takes a wire, of a structure or of the function, from its first point to its second on the screen.
pub(crate) fn light_edge(painter: &egui::Painter, edge: [Pos2; 2], ink: egui::Color32, zoom: f32) {
    painter.line_segment(edge, egui::Stroke::new((3.0 * zoom).max(2.0), ink));
}

/// The side of a square where the wire that makes it ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Side {
    Left,
    Right,
}

/// The square to come on an edge, its middle at `middle` on the screen: full, or with the lines of its `sign`, in hundredths from
/// there; the wire reaches its terminal on the side `wired`, and nothing has the other one yet.
pub(crate) fn paint_square(painter: &egui::Painter, middle: Pos2, sign: &[&[(i64, i64)]], wired: Side, (theme, zoom): (Theme, f32)) {
    paint_wired_square(painter, middle, sign, wired, (theme, zoom));
    let line = egui::Stroke::new((1.2 * zoom).max(1.0), theme.color("select.stroke"));
    painter.circle(middle + to_the_free_side(wired) * zoom, 2.5 * zoom, theme.color("node.fill"), line);
}

/// From the middle of a square to the terminal that the wire on the side `wired` does not reach, in units.
fn to_the_free_side(wired: Side) -> Vec2 {
    Vec2::new(if wired == Side::Left { terminal_at() } else { -terminal_at() }, 0.0)
}

/// [`paint_square`] without the terminal that nothing has yet.
pub(crate) fn paint_wired_square(painter: &egui::Painter, middle: Pos2, sign: &[&[(i64, i64)]], wired: Side, (theme, zoom): (Theme, f32)) {
    let (ink, ground) = (theme.color("select.stroke"), theme.color("node.fill"));
    let line = |width: f32| egui::Stroke::new((width * zoom).max(1.0), ink);
    let box_of = Rect::from_center_size(middle, Vec2::splat(style::crossing() as f32 / 100.0 * zoom));
    let corners = style::radius() as f32 / 100.0 * zoom;
    painter.rect(box_of, corners, if sign.is_empty() { ink } else { ground }, line(1.5), egui::StrokeKind::Middle);
    for points in sign {
        let points = points.iter().map(|&(x, y)| middle + Vec2::new(x as f32, y as f32) / 100.0 * zoom);
        painter.add(egui::Shape::line(points.collect(), line(1.2)));
    }
    painter.circle_filled(middle - to_the_free_side(wired) * zoom, 3.0 * zoom, ink);
}

/// The wire to the notch that nothing reads and that the terminal `port` stands for, by either of its sides, as the drawing names it for
/// `wire.disconnect` (commands.md 6.7): `k -> total.k`; none for another terminal.
pub(crate) fn unread_wire(drawing: &Drawing, port: usize) -> Option<String> {
    let found = drawing.ports.get(port).filter(|port| port.unread)?;
    let outside = if found.input { found } else { drawing.ports.get(found.facing.unwrap_or(port))? };
    let structure = &drawing.placed.get(outside.placed?)?.key;
    let mut branches = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).flat_map(|wire| wire.branches.iter().flatten());
    let to_it = |branch: &&BranchOf| branch.node.as_ref() == Some(structure) && branch.unread.as_deref() == Some(outside.enters_as());
    branches.find(to_it).map(|branch| branch.wire.wire.clone())
}
