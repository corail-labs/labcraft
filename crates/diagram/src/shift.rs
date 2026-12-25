//! How far the whole drawing moved from one drawing of a function to the next, which the canvas follows and the figure
//! of stability leaves out (notation 2.1, #266).

use std::collections::{HashMap, HashSet};

use crate::Drawing;

/// How far the whole drawing moved from `old` to `new`, the same function drawn again, in hundredths. When the file placed
/// nodes in one frame and in no other, by the origin of that frame ([`frame_of_the_move`]): they stay where they were
/// dropped, in the frame of the function as in that of a structure (decision of the owner, 2026-12-17, #755). Otherwise,
/// across by the frame of the function: a node that the file places left of it moves the whole drawing (spec 11), or by
/// that of a structure which grew to the left, or came back, for a waypoint or an open wire (#887); down by the shift that the most nodes share, so that the most nodes stay still on the screen: a placement that grows upward
/// moves everything below its new top, and a node that the file places above the frame does too. Only the nodes found
/// again by their key count for that shift, among them those that kept their place across and whose `layout` entry did not
/// change: a node that a move, an undo or an agent put elsewhere moved, whatever the others did. On a tie, the shift of the
/// frame, then the smallest.
pub fn shift_between(old: &Drawing, new: &Drawing) -> (i64, i64) {
    let frame = match (old.bodies.first(), new.bodies.first()) {
        (Some(old), Some(new)) => (new.origin.0 - old.origin.0, new.origin.1 - old.origin.1),
        _ => (0, 0),
    };
    let was: HashMap<&str, usize> =
        old.placed.iter().enumerate().filter(|(_, placed)| !placed.key.is_empty()).map(|(at, placed)| (placed.key.as_str(), at)).collect();
    if let Some((was, now)) = frame_of_the_move(old, new, &was)
        && let (Some(was), Some(now)) = (old.bodies.get(was), new.bodies.get(now))
    {
        return (now.origin.0 - was.origin.0, now.origin.1 - was.origin.1);
    }
    let mut counts: HashMap<i64, usize> = HashMap::new();
    for placed in &new.placed {
        if let Some(was) = was.get(placed.key.as_str()).and_then(|&at| old.placed.get(at))
            && was.at == placed.at
            && placed.x - was.x == frame.0
        {
            *counts.entry(placed.y - was.y).or_default() += 1;
        }
    }
    let down =
        counts.into_iter().max_by_key(|&(dy, count)| (count, dy == frame.1, std::cmp::Reverse(dy.abs()), dy > 0)).map_or(frame.1, |(dy, _)| dy);
    (across_of_a_frame_that_grew(old, new).unwrap_or(frame.0), down)
}

/// How far the origin moved across in the structures whose frame does not grow as far to the left as it did: a structure
/// placed automatically keeps its box, so what is in it moves right with its origin. None when no frame did, or when they
/// did not all move as far.
fn across_of_a_frame_that_grew(old: &Drawing, new: &Drawing) -> Option<i64> {
    let grown = |body: &crate::BodyDrawn| body.origin.0 - body.frame.0;
    let mut shifts = same_frames(old, new).into_iter().enumerate().skip(1).filter_map(|(was, now)| {
        let (was, now) = (old.bodies.get(was)?, new.bodies.get(now?)?);
        (grown(was) != grown(now)).then_some(now.origin.0 - was.origin.0)
    });
    let first = shifts.next()?;
    shifts.all(|other| other == first).then_some(first)
}

/// The frame where the file placed nodes from `old` to `new`, by its index in each: that of the function, the body of a
/// loop, or an arm. A node that the file places there came into it (`node.add` or `node.reframe` with `at`, a structure
/// drawn around nodes), or else went from it, or moved in it; one that came into a frame went from another, which does
/// not count. A structure off the error chain stands on what is below it, so a frame of it that grows downward rises, and
/// the nodes placed in it with it (#724); in the frame of the function, the axis follows the first node of the chain
/// (notation 2.1). None when the file placed no node, or nodes of several frames: a node that came or went free, which the
/// placement puts, does not count, nor one in a structure keyed by its rank, which another edit can give to another. A
/// node whose `layout` entry came or went without moving it in its frame, as the setting "fix every node at the first
/// move" writes them, did not move. `by_key`: the nodes of `old` by their key.
fn frame_of_the_move(old: &Drawing, new: &Drawing, by_key: &HashMap<&str, usize>) -> Option<(usize, usize)> {
    let kept: HashSet<&str> = new.placed.iter().map(|placed| placed.key.as_str()).collect();
    let frames = same_frames(old, new);
    let mut was_of: Vec<Option<usize>> = vec![None; new.bodies.len()];
    for (was, now) in frames.iter().enumerate().filter_map(|(was, now)| Some((was, (*now)?))) {
        if let Some(slot) = was_of.get_mut(now) {
            *slot = Some(was);
        }
    }
    let (mut moved, mut came, mut went) = (Vec::new(), Vec::new(), Vec::new());
    // The nodes that no key follows, by frame. A node without a name is keyed by its rank, and its first move gives it a
    // label, which can move its line too (commands.md 6.7): nothing says which it was. But such a move keeps their number
    // in the frame, changes their entries, and no key but a label comes, nor goes at its undo.
    let mut loose: Vec<(Loose, Loose)> = vec![Default::default(); new.bodies.len()];
    for (at, placed) in new.placed.iter().enumerate() {
        let known = by_key.get(placed.key.as_str()).filter(|_| !by_rank(&placed.key)).and_then(|&before| Some((before, old.placed.get(before)?)));
        match known {
            Some((before, was)) if was.at != placed.at && !same_place(old.in_frame(before), new.in_frame(at)) => {
                moved.push((was.body, placed.body));
            }
            Some(_) => {}
            None => {
                if placed.at.is_some()
                    && steady(&placed.key)
                    && let Some(was) = was_of.get(placed.body).copied().flatten()
                {
                    came.push(((was, placed.body), last_of(&placed.key)));
                }
                loose.get_mut(placed.body)?.1.add(placed);
            }
        }
    }
    for placed in old.placed.iter().filter(|placed| by_rank(&placed.key) || !kept.contains(placed.key.as_str())) {
        let now = frames.get(placed.body).copied().flatten();
        if placed.at.is_some()
            && steady(&placed.key)
            && let Some(now) = now
        {
            went.push(((placed.body, now), last_of(&placed.key)));
        }
        if let Some(of_frame) = now.and_then(|body| loose.get_mut(body)) {
            of_frame.0.add(placed);
        }
    }
    for (was, now) in frames.iter().enumerate().filter_map(|(was, now)| Some((was, (*now)?))) {
        let Some((before, after)) = loose.get_mut(now) else { continue };
        before.entries.sort_unstable();
        after.entries.sort_unstable();
        let labelled = (!before.labels && !after.names) || (!after.labels && !before.names);
        if labelled && before.entries.len() == after.entries.len() && before.entries != after.entries {
            moved.push((was, now));
        }
    }
    // A node keyed again in the same frame, as when an arm before its own goes, neither came nor went.
    let (came, went): (Vec<_>, Vec<_>) = (
        came.iter().filter(|node| !went.contains(node)).map(|&(frame, _)| frame).collect(),
        went.iter().filter(|node| !came.contains(node)).map(|&(frame, _)| frame).collect(),
    );
    let touched = if came.is_empty() { went } else { came };
    let &frame = touched.first().or(moved.first())?;
    touched.iter().chain(&moved).all(|&other| other == frame).then_some(frame)
}

/// The nodes of a frame, in one drawing, that no key follows to the other.
#[derive(Clone, Default)]
struct Loose {
    /// Their `node … at` entries, none for a node placed automatically.
    entries: Vec<Option<(i64, i64)>>,
    /// Whether one is keyed by its label, and one by the name of its line.
    labels: bool,
    names: bool,
}

impl Loose {
    fn add(&mut self, placed: &crate::Placed) {
        self.entries.push(placed.at);
        if !by_rank(&placed.key) {
            let label = last_of(&placed.key).starts_with('#');
            self.labels |= label;
            self.names |= !label;
        }
    }
}

/// What designates a node in its body, the last part of its key: its label (`#low`), the name of its line, or its rank.
fn last_of(key: &str) -> &str {
    key.rsplit('/').next().unwrap_or_default()
}

/// Whether a key is that of a node without a name, its rank among those of its body (`~1`), which another edit can give
/// to another node.
fn by_rank(key: &str) -> bool {
    let last = last_of(key);
    last.is_empty() || last.starts_with('~')
}

/// Whether a key names its node whatever the other edits: neither the node nor a structure around it is keyed by its rank.
fn steady(key: &str) -> bool {
    key.split('/').all(|part| !part.is_empty() && !part.starts_with('~'))
}

/// Whether a node stands where it stood in its frame, to less than a unit: an entry is written in whole units.
fn same_place(was: Option<(i64, i64)>, now: Option<(i64, i64)>) -> bool {
    was.zip(now).is_some_and(|(was, now)| (was.0 - now.0).abs() < 100 && (was.1 - now.1).abs() < 100)
}

/// The bodies of `old` in `new`, by their index: that of the function, and each body of a structure, found by the key of
/// the structure and, for an arm, its patterns: an arm that goes changes the place of those after it.
fn same_frames(old: &Drawing, new: &Drawing) -> Vec<Option<usize>> {
    let holds: HashMap<&str, &[usize]> = new.placed.iter().map(|placed| (placed.key.as_str(), placed.holds.as_slice())).collect();
    let mut frames = vec![None; old.bodies.len()];
    if let Some(function) = frames.first_mut() {
        *function = Some(0);
    }
    for placed in &old.placed {
        let mut left: Vec<usize> = holds.get(placed.key.as_str()).copied().unwrap_or_default().to_vec();
        for &was in &placed.holds {
            if let Some(at) = left.iter().position(|&now| patterns(new, now) == patterns(old, was))
                && let Some(frame) = frames.get_mut(was)
            {
                *frame = Some(left.remove(at));
            }
        }
    }
    frames
}

/// The patterns of an arm, as the text writes them; empty for another body.
fn patterns(drawing: &Drawing, body: usize) -> Option<&str> {
    drawing.bodies.get(body).map(|body| body.arm.as_str())
}
