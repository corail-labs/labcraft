//! A wire routed by hand (notation 2.4, 2.6): Alt and a drag on a segment moves it across, on the grid of 8, the
//! segments on each side following, and the drop writes `wire … via` (`wire.route`). A segment that leaves a terminal
//! gets a jog 16 from it, so that the wire still leaves the terminal in its direction *(proposed)*. Where the wire comes
//! back along the line of the segment, all that it has on that line moves with it (#960). A segment that several wires of
//! the value share moves for all: the one dragged gets the route, and each other one that shared it becomes its branch,
//! its junction where it left the segment (decision of the owner, 2026-11-17). Nothing is written during the drag, and
//! the rest of the drawing stays where it is (decision of the owner, 2026-11-17).

use egui::Pos2;
use labcraft_diagram::Drawing;

/// How far from a terminal a segment that leaves it jogs, in hundredths *(proposed)*.
const JOG: i64 = 1_600;
/// The grid that a segment moved and a junction stand on, in hundredths (notation 2.5).
pub(crate) const GRID: i64 = 800;

/// How the move goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum State {
    Dragging,
    /// Asked of the host: shown until the new drawing comes, or for a while.
    Asked,
}

/// A segment being moved.
pub(crate) struct Rerouting {
    /// The wire, by its group in [`Drawing::groups`].
    pub group: usize,
    /// The reader whose segment moves, by its rank in the readers of the wire.
    pub reader: usize,
    pub segment: usize,
    /// Whether the segment is vertical: it moves across, to the left or the right.
    pub vertical: bool,
    /// Where the press was, in units.
    pub from: Pos2,
    /// How far the segment goes across, in hundredths, on the grid of the frame.
    pub by: i64,
    pub state: State,
    pub asked_at: Option<f64>,
    /// The open wire whose segment moves (notation 2.7): its line is its path, and its end stays.
    pub open: Option<crate::OpenEnd>,
}

/// A point of a path in hundredths.
type At = (i64, i64);

impl Rerouting {
    /// The segment of the wire `group` nearest `at`, within `reach` units: of the reader whose segment there is the longest.
    /// None for a wire that no `wire` entry can name, or a segment that a terminal reaches from above.
    pub fn grab(drawing: &Drawing, group: usize, at: Pos2, reach: f32) -> Option<Rerouting> {
        let wire = drawing.groups.get(group)?.wire.as_ref()?;
        let mut best: Option<(usize, usize, i64)> = None;
        for (reader, (_, path)) in wire.readers.iter().enumerate() {
            if wire.entries.get(reader).is_none_or(Option::is_none) {
                continue;
            }
            for (segment, pair) in path.windows(2).enumerate() {
                let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
                if !crate::select::near_segment(at, a, b, reach) {
                    continue;
                }
                let length = (b.0 - a.0).abs() + (b.1 - a.1).abs();
                if best.is_none_or(|(_, _, longest)| length > longest) {
                    best = Some((reader, segment, length));
                }
            }
        }
        let (reader, segment, _) = best?;
        let path = &wire.readers.get(reader)?.1;
        let (a, b) = (*path.get(segment)?, *path.get(segment + 1)?);
        let vertical = a.0 == b.0;
        // The last vertical into a terminal on the top or the bottom edge has nowhere to go, nor the horizontal at the
        // height it is reached from, which the drawing keeps, with what comes back along it.
        let into_edge = matches!((path.len().checked_sub(2).and_then(|at| path.get(at)), path.last()), (Some(a), Some(b)) if a.0 == b.0);
        if into_edge && on_line(path, segment)?.1 + 2 >= path.len() {
            return None;
        }
        Some(Rerouting { group, reader, segment, vertical, from: at, by: 0, state: State::Dragging, asked_at: None, open: None })
    }

    /// The segment of the open wire `group` nearest `at`, within `reach` units (notation 2.7, decision of the owner,
    /// 2026-12-17): it moves as the segment of another wire does, its end staying where it is.
    pub fn grab_open(drawing: &Drawing, group: usize, at: Pos2, reach: f32) -> Option<Rerouting> {
        let open = crate::open::of_group(drawing, group)?;
        let path = crate::open::path(drawing, group);
        let (segment, a, b) = path.windows(2).enumerate().find_map(|(segment, pair)| match pair {
            &[a, b] if crate::select::near_segment(at, a, b, reach) => Some((segment, a, b)),
            _ => None,
        })?;
        let vertical = a.0 == b.0;
        Some(Rerouting { group, reader: 0, segment, vertical, from: at, by: 0, state: State::Dragging, asked_at: None, open: Some(open.end) })
    }

    /// The path that moves: the line of an open wire, or the path of the reader dragged.
    fn path<'d>(&self, drawing: &'d Drawing) -> Option<&'d [At]> {
        if self.open.is_some() {
            return Some(crate::open::path(drawing, self.group));
        }
        Some(&drawing.groups.get(self.group)?.wire.as_ref()?.readers.get(self.reader)?.1)
    }

    /// The same move over a new drawing, while it is dragged and its wire is drawn there along the same path; none
    /// otherwise.
    pub fn again(&self, old: &Drawing, new: &Drawing) -> Option<Rerouting> {
        if self.state != State::Dragging {
            return None;
        }
        // An open wire, found again by its value and its end, drawn along the same line.
        if let Some(end) = &self.open {
            let line = crate::open::path(old, self.group);
            let group = (0..new.groups.len())
                .find(|&group| crate::open::of_group(new, group).is_some_and(|found| &found.end == end) && crate::open::path(new, group) == line)?;
            return Some(Rerouting { group, asked_at: None, open: self.open.clone(), ..*self });
        }
        let wire = old.groups.get(self.group)?.wire.as_ref()?;
        let (_, path) = wire.readers.get(self.reader)?;
        new.groups.iter().enumerate().find_map(|(group, drawn)| {
            let other = drawn.wire.as_ref()?;
            if other.value != wire.value || other.body != wire.body {
                return None;
            }
            let reader = other.readers.iter().position(|(_, other)| other == path)?;
            Some(Rerouting {
                group,
                reader,
                segment: self.segment,
                vertical: self.vertical,
                from: self.from,
                by: self.by,
                state: self.state,
                asked_at: None,
                open: None,
            })
        })
    }

    /// The pointer at `at`: the segment goes across by as much, on the grid of 8 of the frame of the wire.
    pub fn set_at(&mut self, drawing: &Drawing, at: Pos2) {
        let Some((a, _)) = self.ends(drawing) else { return };
        let origin = origin_of(drawing, self.group);
        let (line, start, delta) = if self.vertical { (a.0, origin.0, at.x - self.from.x) } else { (a.1, origin.1, at.y - self.from.y) };
        let wanted = line + (delta * 100.0).round() as i64;
        self.by = snap(wanted, start) - line;
    }

    fn ends(&self, drawing: &Drawing) -> Option<(At, At)> {
        let path = self.path(drawing)?;
        Some((*path.get(self.segment)?, *path.get(self.segment + 1)?))
    }

    /// The routes that the drop writes: the reader dragged and the readers that share the segment, each by its name as
    /// `wire.route` takes it, with its new path in hundredths and its points in units of its frame.
    pub fn routes(&self, drawing: &Drawing) -> Vec<(String, Vec<At>, Vec<At>)> {
        let Some(wire) = drawing.groups.get(self.group).and_then(|group| group.wire.as_ref()) else { return Vec::new() };
        // An open wire: its line moved, and its waypoints; its last segment reaches its end, which stays (`at`). A branch
        // keeps its junction, where its line starts, first (notation 2.4, #853).
        if let Some(end) = &self.open {
            let path = crate::open::path(drawing, self.group);
            let Some(moved) = moved(path, self.segment, self.by, self.vertical).filter(|_| self.by != 0) else { return Vec::new() };
            let origin = origin_of(drawing, self.group);
            let points = match crate::open::trunk(drawing, self.group) {
                Some(trunk) => trunk.last().copied().into_iter().chain(vias_of(drawing, wire.body, &moved, Start::Branch(&trunk), true)).collect(),
                None => vias_of(drawing, wire.body, &moved, Start::Source, true),
            };
            let via: Vec<At> = points.into_iter().map(|(x, y)| (unit(x - origin.0), unit(y - origin.1))).collect();
            return vec![(end.wire(), moved, via)];
        }
        let Some((_, path)) = wire.readers.get(self.reader) else { return Vec::new() };
        if self.by == 0 {
            return Vec::new();
        }
        let Some(line) = on_line(path, self.segment).and_then(|(first, end)| path.get(first..=end)) else { return Vec::new() };
        let Some(moved) = moved(path, self.segment, self.by, self.vertical) else { return Vec::new() };
        let origin = origin_of(drawing, self.group);
        let units = |points: &[At]| -> Vec<At> { points.iter().map(|&(x, y)| (unit(x - origin.0), unit(y - origin.1))).collect() };
        // The readers that leave it before the segment are the trunk it keeps: it leaves the last of them there, its
        // junction; those that run along the segment, or along what moves with it, follow it.
        let mut junction: Option<(usize, i64, At)> = None;
        let mut followers = Vec::new();
        for (rank, (_, other)) in wire.readers.iter().enumerate() {
            if rank == self.reader {
                continue;
            }
            if line.windows(2).any(|pair| matches!(pair, &[a, b] if shares(other, a, b))) {
                followers.push(rank);
                continue;
            }
            let Some((_, point)) = split(path, other) else { continue };
            if let Some((segment, distance)) = along(&moved, point)
                && junction.is_none_or(|(best, far, _)| (segment, distance) > (best, far))
            {
                junction = Some((segment, distance, point));
            }
        }
        let mut out = Vec::new();
        let on_units = |(x, y): At| (x - origin.0) % 100 == 0 && (y - origin.1) % 100 == 0;
        let own = match junction.filter(|&(_, _, point)| on_units(point)).and_then(|(_, _, point)| Some((point, rest_from(&moved, point)?))) {
            Some((point, rest)) => {
                let mut points = vec![point];
                let trunk = labcraft_diagram::prefix_to(&moved, point).unwrap_or_default();
                points.extend(vias_of(drawing, wire.body, &rest, Start::Branch(&trunk), false));
                points
            }
            None => vias_of(drawing, wire.body, &moved, Start::Source, false),
        };
        if let Some(Some(name)) = wire.entries.get(self.reader) {
            let before = labcraft_diagram::pills_before(drawing, self.group, self.reader);
            out.push((name.clone(), labcraft_diagram::outside_pills(moved.clone(), before, &own), units(&own)));
        }
        for rank in followers {
            let (Some(Some(name)), Some((_, other))) = (wire.entries.get(rank), wire.readers.get(rank)) else { continue };
            // Where it leaves the route dragged, moved with the segment when it left on it.
            let Some((_, split)) = split(path, other) else { continue };
            let shifted = if self.vertical { (split.0 + self.by, split.1) } else { (split.0, split.1 + self.by) };
            let Some(point) = [shifted, split].into_iter().find(|&point| on_path(&moved, point) && on_units(point)) else { continue };
            // From the last point that the two have in common on, since it may have passed there once before it leaves.
            let common = path.iter().zip(other).take_while(|(a, b)| a == b).count();
            let Some(rest) = other.get(common.saturating_sub(1)..).and_then(|other| rest_from(other, split)) else { continue };
            let mut bends = labcraft_diagram::turns(other);
            let mut points = vec![point];
            // Across or down from the junction to where the rest of it goes on, which keeps its shape.
            let mut tail = rest.clone();
            if let Some(first) = tail.first_mut() {
                *first = point;
            }
            if let Some(&next) = rest.get(1)
                && point != split
            {
                let corner = if next.0 == split.0 { (split.0, point.1) } else { (point.0, split.1) };
                tail.insert(1, corner);
            }
            let tail = labcraft_diagram::simplify_keeping(tail, &bends);
            let trunk = labcraft_diagram::prefix_to(&moved, point).unwrap_or_default();
            points.extend(vias_of(drawing, wire.body, &tail, Start::Branch(&trunk), false));
            let mut drawn = trunk;
            drawn.extend(tail.iter().skip(1));
            bends.extend(labcraft_diagram::turns(&moved));
            let before = labcraft_diagram::pills_before(drawing, self.group, rank);
            let drawn = labcraft_diagram::simplify_keeping(drawn, &bends);
            out.push((name.clone(), labcraft_diagram::outside_pills(drawn, before, &points), units(&points)));
        }
        out
    }
}

/// Whether `path` runs along part of the segment from `a` to `b`, more than a point of it.
fn shares(path: &[At], a: At, b: At) -> bool {
    path.windows(2).any(|pair| {
        let (Some(&p), Some(&q)) = (pair.first(), pair.get(1)) else { return false };
        let overlap = |p0: i64, p1: i64, q0: i64, q1: i64| p0.max(p1).min(q0.max(q1)) > p0.min(p1).max(q0.min(q1));
        (a.0 == b.0 && p.0 == q.0 && p.0 == a.0 && overlap(a.1, b.1, p.1, q.1))
            || (a.1 == b.1 && p.1 == q.1 && p.1 == a.1 && overlap(a.0, b.0, p.0, q.0))
    })
}

/// The segment of `path` that `at` lies on first, and how far along it.
fn along(path: &[At], at: At) -> Option<(usize, i64)> {
    path.windows(2).enumerate().find_map(|(index, pair)| match pair {
        &[a, b] if on(a, b, at) => Some((index, (at.0 - a.0).abs() + (at.1 - a.1).abs())),
        _ => None,
    })
}

/// The part of `path` from `at` on, `at` first.
fn rest_from(path: &[At], at: At) -> Option<Vec<At>> {
    let (segment, _) = along(path, at)?;
    let mut rest = vec![at];
    rest.extend(path.get(segment + 1..)?.iter().copied().skip_while(|&point| point == at));
    Some(rest)
}

/// The points of `path` on the line of its segment `segment`, by the places of the first and the last: its two ends, and
/// those before and after it where the wire comes back along that line, at a waypoint (notation 2.2, #679).
fn on_line(path: &[At], segment: usize) -> Option<(usize, usize)> {
    let (a, b) = (*path.get(segment)?, *path.get(segment + 1)?);
    let there = |point: &&At| if a.0 == b.0 { point.0 == a.0 } else { point.1 == a.1 };
    let before = path.get(..segment)?.iter().rev().take_while(there).count();
    let after = path.get(segment + 2..)?.iter().take_while(there).count();
    Some((segment - before, segment + 1 + after))
}

/// The origin of the coordinates of the frame of a wire, in hundredths (spec 11).
fn origin_of(drawing: &Drawing, group: usize) -> At {
    drawing.groups.get(group).and_then(|group| group.wire.as_ref()).and_then(|wire| drawing.bodies.get(wire.body)).map_or((0, 0), |body| body.origin)
}

/// `value` on the grid of 8 that starts at `start`.
pub(crate) fn snap(value: i64, start: i64) -> i64 {
    start + (value - start + GRID / 2).div_euclid(GRID) * GRID
}

/// Hundredths to units, rounded.
pub(crate) fn unit(hundredths: i64) -> i64 {
    (hundredths + 50).div_euclid(100)
}

fn on(a: At, b: At, at: At) -> bool {
    labcraft_diagram::on_segment(a, b, at)
}

fn on_path(path: &[At], at: At) -> bool {
    path.windows(2).any(|pair| matches!(pair, &[a, b] if on(a, b, at)))
}

/// The path with its segment `segment` moved across by `by`, and with it the segments before and after it on its line,
/// where the wire comes back along it (#960): the segments on each side follow; one that leaves a terminal gets a jog 16
/// from it. None when the segment at a terminal is too short for its jogs.
pub(crate) fn moved(path: &[At], segment: usize, by: i64, vertical: bool) -> Option<Vec<At>> {
    let (first, end) = on_line(path, segment)?;
    let line = path.get(first..=end)?;
    let shift = |point: At| if vertical { (point.0 + by, point.1) } else { (point.0, point.1 + by) };
    // Along a segment, from `from` toward `to`, by `step`.
    let toward = |from: At, to: At, step: i64| ((from.0 + (to.0 - from.0).signum() * step), (from.1 + (to.1 - from.1).signum() * step));
    let (leaves, reaches) = (first == 0, end + 1 == path.len());
    for (at, pair) in line.windows(2).enumerate() {
        let &[a, b] = pair else { continue };
        let jogs = i64::from(leaves && at == 0) + i64::from(reaches && at + 2 == line.len());
        if jogs > 0 && (b.0 - a.0).abs() + (b.1 - a.1).abs() <= JOG * jogs {
            return None;
        }
    }
    let mut out: Vec<At> = path.get(..first).unwrap_or_default().to_vec();
    if let (true, &[a, b, ..]) = (leaves, line) {
        let stub = toward(a, b, JOG);
        out.extend([a, stub, shift(stub)]);
    }
    let between = line.get(usize::from(leaves)..line.len() - usize::from(reaches)).unwrap_or_default();
    out.extend(between.iter().copied().map(shift));
    if let (true, &[.., a, b]) = (reaches, line) {
        let stub = toward(b, a, JOG);
        out.extend([shift(stub), stub, b]);
    }
    out.extend(path.get(end + 1..).unwrap_or_default());
    // The bends that the wire comes back from stay, moved with the line or not.
    let mut bends = labcraft_diagram::turns(path.get(..=first).unwrap_or_default());
    bends.extend(labcraft_diagram::turns(line).into_iter().map(shift));
    bends.extend(labcraft_diagram::turns(path.get(end..).unwrap_or_default()));
    Some(labcraft_diagram::simplify_keeping(out, &bends))
}

/// Where `other` leaves `path`, both from one source: the segment of `path` it leaves on, and the point. None when it
/// does not leave it (the same path) or they share nothing.
fn split(path: &[At], other: &[At]) -> Option<(usize, At)> {
    if path.first() != other.first() {
        return None;
    }
    let mut index = 0;
    while index + 1 < path.len() && index + 1 < other.len() {
        let (Some(&a), Some(&b), Some(&c)) = (path.get(index), path.get(index + 1), other.get(index + 1)) else { break };
        if b == c {
            index += 1;
            continue;
        }
        // Along the same line from `a`: they part where the shorter ends.
        let same_line = (a.0 == b.0 && a.0 == c.0 && (b.1 - a.1).signum() == (c.1 - a.1).signum())
            || (a.1 == b.1 && a.1 == c.1 && (b.0 - a.0).signum() == (c.0 - a.0).signum());
        if !same_line {
            return Some((index, a));
        }
        let nearer = if (b.0 - a.0).abs() + (b.1 - a.1).abs() < (c.0 - a.0).abs() + (c.1 - a.1).abs() { b } else { c };
        return Some((if nearer == b { index + 1 } else { index }, nearer));
    }
    if path.len() == other.len() {
        return None;
    }
    Some((index, *path.get(index)?))
}

/// Where a path given to [`vias_of`] starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start<'a> {
    /// At the source of the wire, which it leaves across: across, then down to the first waypoint. An output off its
    /// default side is left round its block first, as the drawing has it (spec 11.2, #852).
    Source,
    /// At the junction of a branch, a waypoint: the wire up to it, its trunk, the junction last. The corner to the next is
    /// free (notation 2.2, #685), and turns from the junction as from the end of the trunk.
    Branch(&'a [At]),
}

/// The points of `wire … via` that route `path`, a wire of the body `body`, as the drawing would (notation 2.2): the end
/// of each vertical, the last segment, which the reader's own approach draws, left out; for an `open` wire, its last
/// point is its end, which `at` gives, and reached as a waypoint is. From one point to the next, the drawing takes the
/// corner that [`labcraft_diagram::Walls`] gives; where that is not the way of `path`, its points between are written
/// too, a corner or a bend that the route comes back from (#679), so that the wire dropped keeps the path dragged (#685,
/// #834); so is such a bend on the way across to the reader, and the end of a vertical that comes back to the height of
/// the reader is not, since its approach goes there (#960). From an output off its default side, nothing is written on
/// the way round its block, which the drawing takes by itself (#852).
pub(crate) fn vias_of(drawing: &Drawing, body: usize, path: &[At], start: Start<'_>, open: bool) -> Vec<At> {
    let Some(&first) = path.first() else { return Vec::new() };
    // The way round the block of an output off its default side, which the drawing takes by itself (spec 11.2, #852): the points are those of the path from where it ends, which the wire leaves across.
    let (way, rest) = match start {
        Start::Source => past_its_block(drawing, body, path).unzip(),
        Start::Branch(_) => (None, None),
    };
    let path = rest.as_deref().unwrap_or(path);
    let segments = path.len().saturating_sub(1);
    // By their place in `path`: the ends of the verticals, then the end of an open wire.
    let mut targets: Vec<usize> = (1..segments).filter(|&at| matches!((path.get(at - 1), path.get(at)), (Some(a), Some(b)) if a.0 == b.0)).collect();
    if open && segments > 0 {
        targets.push(segments);
    }
    if !open
        && let [.., before, at] = *targets.as_slice()
        && before + 1 == at
    {
        targets.pop();
    }
    // The route that the drawing makes through the points written so far, from the source or along the trunk.
    let mut route = match (start, way) {
        (_, Some(way)) => way,
        (Start::Branch(trunk), None) if trunk.last() == Some(&first) => trunk.to_vec(),
        _ => vec![first],
    };
    let mut walls = labcraft_diagram::Walls::of(drawing, body);
    // From the source, across then down to the first point; from a waypoint, by the corner of the drawing.
    let mut step = |route: &mut Vec<At>, to: At, leaves: bool| {
        if leaves {
            labcraft_diagram::through_points(route, [&to]);
        } else {
            walls.turn(route, to);
        }
    };
    let mut out = Vec::new();
    let mut last = 0;
    for (rank, &at) in targets.iter().enumerate() {
        let Some(&target) = path.get(at) else { continue };
        let leaves = rank == 0 && start == Start::Source;
        let before = route.len();
        step(&mut route, target, leaves);
        // The points of `path` between the last point written and this one: none in line, one at a corner.
        let between = path.get(last + 1..at).unwrap_or_default();
        let agrees = match between {
            [] => true,
            [corner] => route.get(before) == Some(corner),
            _ => false,
        };
        if !agrees {
            route.truncate(before);
            for (rank, &point) in between.iter().enumerate() {
                out.push(point);
                step(&mut route, point, leaves && rank == 0);
            }
            step(&mut route, target, false);
        }
        if at < segments {
            out.push(target);
        }
        last = at;
    }
    let after = path.get(last..).unwrap_or_default();
    if let Some(bend) = labcraft_diagram::turns(after).last()
        && let Some(at) = after.iter().rposition(|point| point == bend)
    {
        out.extend(after.get(1..=at).unwrap_or_default());
    }
    out
}

/// The way that `path`, from its source, takes round the block of an output off its default side, as the drawing gives
/// it ([`labcraft_diagram::leaving`]), and the rest of `path` from where that way ends, on the right edge of the block;
/// none for an output that the wire leaves across, or a path that leaves it another way (a segment of that way dragged).
/// The way ends along the lane of the wire, where the route goes on either way: back over the block too, where the drawing
/// leaves out the end of the way (#852).
fn past_its_block(drawing: &Drawing, body: usize, path: &[At]) -> Option<(Vec<At>, Vec<At>)> {
    let way = labcraft_diagram::leaving(drawing, body, *path.first()?);
    let (&end, before) = way.split_last()?;
    let (Some(&last), Some(after)) = (before.last(), path.get(before.len()..)) else { return None };
    let along = |point: &At| point.1 == last.1 && point.1 == end.1;
    if path.get(..before.len()) != Some(before) || !after.first().is_some_and(along) {
        return None;
    }
    let mut rest = vec![end];
    rest.extend(after.iter().copied().filter(|&point| point != end));
    Some((way, rest))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Worked by hand: a straight wire from (0, 0) to (100 units, 0), its one segment moved down by 24.
    #[test]
    fn a_straight_wire_moved_jogs_at_each_end() {
        let path = [(0, 0), (10_000, 0)];
        let found = moved(&path, 0, 2_400, false).unwrap();
        assert_eq!(found, [(0, 0), (1_600, 0), (1_600, 2_400), (8_400, 2_400), (8_400, 0), (10_000, 0)]);
        // Across to 16, down to 24; across to 84, down to 0: the last vertical is the reader's own approach.
        assert_eq!(vias_of(&Drawing::default(), 0, &found, Start::Source, false), [(1_600, 2_400), (8_400, 0)]);
        // Too short for its two jogs.
        assert_eq!(moved(&[(0, 0), (3_000, 0)], 0, 800, false), None);
    }

    /// A vertical in the middle moved right by 16: the horizontals on each side stretch, nothing jogs.
    #[test]
    fn a_middle_segment_moved_stretches_its_neighbours() {
        let path = [(0, 0), (4_000, 0), (4_000, 8_000), (10_000, 8_000)];
        let found = moved(&path, 1, 1_600, true).unwrap();
        assert_eq!(found, [(0, 0), (5_600, 0), (5_600, 8_000), (10_000, 8_000)]);
        assert_eq!(vias_of(&Drawing::default(), 0, &found, Start::Source, false), [(5_600, 8_000)]);
    }

    /// #960, worked by hand: a wire along one line from its source to its reader, which goes to 200, back to 150 and on to
    /// 300. Whichever of its segments is dragged, the whole line goes down by 24, with a jog 16 from each terminal.
    #[test]
    fn a_line_that_the_wire_comes_back_along_moves_whole() {
        let path = [(0, 0), (20_000, 0), (15_000, 0), (30_000, 0)];
        let expected = [(0, 0), (1_600, 0), (1_600, 2_400), (20_000, 2_400), (15_000, 2_400), (28_400, 2_400), (28_400, 0), (30_000, 0)];
        for segment in 0..3 {
            assert_eq!(moved(&path, segment, 2_400, false).unwrap(), expected, "segment {segment}");
        }
    }

    /// Two readers of one value: the second leaves the first at (40, 0), going down.
    #[test]
    fn a_reader_leaves_another_where_their_paths_part() {
        let trunk = [(0, 0), (10_000, 0)];
        let branch = [(0, 0), (4_000, 0), (4_000, 8_000), (10_000, 8_000)];
        assert_eq!(split(&trunk, &branch), Some((0, (4_000, 0))));
        assert_eq!(split(&branch, &trunk).map(|(_, point)| point), Some((4_000, 0)));
        assert_eq!(split(&trunk, &trunk), None);
    }

    /// #679 and #834: a bend that the route comes back from, first after the source, stays among the points written:
    /// across to 200, back to 150, then down to 40.
    #[test]
    fn a_bend_the_route_comes_back_from_after_the_source_is_written() {
        let path = [(0, 0), (20_000, 0), (15_000, 0), (15_000, 4_000), (30_000, 4_000)];
        assert_eq!(vias_of(&Drawing::default(), 0, &path, Start::Source, false), [(20_000, 0), (15_000, 0), (15_000, 4_000)]);
    }

    /// #834, worked by hand: a branch leaves its trunk, which comes down at 0 to its junction at (0, 50), across at 50
    /// to 40 then up to 10, a wall on the way across (10 to 30, 46 to 54). Down then across would go back up the trunk,
    /// which the drawing does not do: it goes across too, and only the end of the vertical is written. Taken from the
    /// junction alone, the drawing would turn up at 0: the corner (40, 50) is written so that it keeps the path.
    #[test]
    fn a_branch_turns_from_its_junction_as_from_the_end_of_its_trunk() {
        let wall = labcraft_diagram::BodyDrawn { walls: vec![(1_000, 4_600, 2_000, 800)], ..labcraft_diagram::BodyDrawn::default() };
        let drawing = Drawing { bodies: vec![wall], ..Drawing::default() };
        let rest = [(0, 5_000), (4_000, 5_000), (4_000, 1_000), (9_000, 1_000)];
        let trunk = [(0, 0), (0, 5_000)];
        assert_eq!(vias_of(&drawing, 0, &rest, Start::Branch(&trunk), false), [(4_000, 1_000)]);
        assert_eq!(vias_of(&drawing, 0, &rest, Start::Branch(&[]), false), [(4_000, 5_000), (4_000, 1_000)]);
    }

    #[test]
    fn the_grid_counts_from_the_frame() {
        assert_eq!(snap(1_000, 100), 900);
        assert_eq!(snap(1_300, 100), 1_700);
        assert_eq!(snap(-500, 0), -800);
    }
}
