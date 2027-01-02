//! A wire being drawn (notation 2.4, 2.5, 2.6, 2.7): from a terminal, by a drag, by a click or by W, to a terminal that
//! would take it, one state and one verdict for the three (architecture 15.2). Nothing is written meanwhile. The terminals that would take it get a ring; near one, the wire snaps to it on a square
//! route, the one of a drag (decision of the owner, 2026-11-17), its route coming with the drop; over one that would
//! refuse it, the wire is dashed in `mark.invalid` and the reason stands where it would be dropped. The drop is one
//! `wire.connect`, which judges the wire again (architecture 12.6).

use egui::{Pos2, Vec2};
use kit_i18n::{Said, en, says, tl};
use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use labcraft_diagram::{
    Drawing, Entrance, Exit, FieldFit, FieldOf, Filled, Holds, Inlet, Port, Refusal, Verdict, Wants, arm_around, constant_wiring, entrances, exits,
    field_wiring, fields_for, filled_as, inlets, occupied, refusal_of, type_asked, value_of, wants, wiring,
};

use crate::asking::{self, Asks};
use crate::entering::{self, Does, Entry};
use crate::function_edge::{self, Making};
use crate::inward;

/// A terminal within this many units of the pointer takes a wire dropped there *(proposed)*, or 10 points on the screen
/// when that is more.
pub(crate) const SNAP: f32 = 12.0;
/// A wire asked for keeps showing this long at most, waiting for the new drawing.
pub(crate) const ASKED_SECONDS: f64 = 3.0;
/// How long an old wire takes to retract when a new one replaces it (notation 2.4) *(proposed)*.
pub(crate) const RETRACT_SECONDS: f64 = 0.2;

/// How the wiring goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum State {
    /// The primary button draws it.
    Dragging,
    /// Started by a click or by W (notation 2.6, 2.7): it follows the pointer, each click on the empty canvas adds a bend
    /// and a click on a terminal ends it; Tab goes through the terminals that would take it, Enter wires it, Backspace
    /// takes the last bend away.
    Clicks,
    /// Asked of the host: it shows until the new drawing comes, or the host says it failed.
    Asked,
}

/// What Ctrl and a drag take from a wired terminal (notation 2.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Taken {
    /// A new wire.
    Nothing,
    /// The end of the wire of this input, by its index in [`Drawing::ports`]: it goes to another input.
    Input(usize),
    /// Every wire of this output's value, by the inputs they reach: they come from another output.
    Readers(Vec<usize>),
    /// The inline constant of the input [`Wiring::from`], from its pill: it becomes a named constant that feeds both
    /// inputs (notation 2.6). The pill's top-left corner and the middle of its right edge, in hundredths.
    Constant { corner: (i64, i64), start: (i64, i64) },
}

pub(crate) struct Wiring {
    /// The terminal it starts from, by its index in [`Drawing::ports`]; for Ctrl and a drag on an input, the output of
    /// its wire; on an output, that output.
    pub from: usize,
    pub taken: Taken,
    /// What each terminal would do with it.
    pub verdicts: Vec<Option<Verdict>>,
    /// The pointer, in units.
    pub at: Pos2,
    /// The terminal it would end at: the one it snaps to, or the one that refuses it.
    pub over: Option<usize>,
    /// Where the pointer reached `over` by the notch of its value on the edge of a structure: the wire shows up to there.
    pub notch: Option<Pos2>,
    /// The notch it was drawn from, on the edge of a structure where its value enters: the wire shows from there.
    pub start: Option<Pos2>,
    pub state: State,
    /// When the canvas first saw it asked for, by the time of egui.
    pub asked_at: Option<f64>,
    /// A branch drawn from a wire (notation 2.4): it starts at its junction on the wire.
    pub branch: Option<Branch>,
    /// The bends clicked on the empty canvas, in the order of the clicks (notation 2.7, "A wire by clicks").
    pub bends: Vec<Bend>,
    /// Whether the pointer leads it: it moved since the wire started, so that the list places a node there rather than
    /// beside its terminal.
    pub pointer: bool,
    /// The open wire it was taken up from (notation 2.7, "An open wire"): its drawing hides while it is drawn, and the
    /// command that ends it removes it first, in the same step.
    pub open: Option<crate::open::Open>,
    /// Whether the last click added a bend: the first click of a double-click adds none (notation 2.7).
    pub bent: bool,
    /// The field of its value that it carries, from "Take a field ▸" (notation 2.7, "A field of a struct"): each input is
    /// judged by the type of the field, and the wire written from the path. None for the value itself.
    pub field: Option<FieldOf>,
    /// For each terminal that refuses the value for its type, the fields of its struct offered there, when one fits
    /// (notation 2.7): worked out once when the wire starts, by the type of each end, not on each frame.
    pub field_fits: Vec<Option<Fits>>,
    /// The left edge of a structure under the pointer, when no terminal is ([`crate::entering`]).
    pub entry: Option<Entry>,
    /// The middle of the square to come on the right edge of a structure under the pointer, where its value goes out ([`crate::parts::exit`]).
    pub exit: Option<Pos2>,
    /// What each structure would do with it there, asked at the first left edge that the pointer meets.
    pub entrances: OnceCell<Vec<Entrance>>,
    /// The edge under the pointer that gives it a new terminal: that of a structure that a wire drawn back from an input asks for its value, or that
    /// of the function.
    pub asks: Option<Asks>,
    /// The type of what it makes on the edge of the function, or why there is none, worked out once, the first time that it is there; none when a drop
    /// there is one on the empty canvas.
    pub made: OnceCell<Option<Result<String, Refusal>>>,
    /// What each structure would do with it there, worked out once, the first time that it goes off the terminals.
    pub askable: OnceCell<Vec<Exit>>,
    /// What each structure would do with it there, asked as `askable`.
    pub inlets: OnceCell<Vec<Inlet>>,
    /// The input that the wire fills by each hole of a line (`b = ?`), by the output of that line; none for a wire from an input.
    pub holes: HashMap<usize, Filled>,
}

/// The fields of a struct offered to a terminal, in the order of their declaration.
pub(crate) type Fits = Arc<[FieldFit]>;

/// A bend of a wire by clicks: on the grid of 8 of the frame where it was clicked, the body of that frame and the point in
/// its units, its `via` (spec 11), and the point on the canvas, in units.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bend {
    pub body: usize,
    pub via: (i64, i64),
    pub at: Pos2,
}

impl Bend {
    /// The same bend over a new drawing: in the frame of the same structure and arm, or of the function; none when that
    /// frame is gone.
    pub fn again(&self, old: &Drawing, new: &Drawing) -> Option<Bend> {
        let key = |drawing: &Drawing, body: usize| {
            let found = drawing.bodies.get(body)?;
            let owner = found.owner.and_then(|owner| drawing.placed.get(owner)).map(|owner| owner.name.clone());
            Some((owner, found.arm.clone()))
        };
        let wanted = key(old, self.body)?;
        let body = (0..new.bodies.len()).find(|&body| key(new, body).as_ref() == Some(&wanted))?;
        let origin = new.bodies.get(body)?.origin;
        Some(Bend { body, via: self.via, at: unit((origin.0 + self.via.0 * 100, origin.1 + self.via.1 * 100)) })
    }
}

/// Where a branch starts: its junction, in hundredths, on the grid of 8 of the frame, on a segment of the wire, and
/// whether that segment is vertical; the body and the origin of its frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Branch {
    pub at: (i64, i64),
    pub vertical: bool,
    pub body: usize,
    pub origin: (i64, i64),
    /// The point of the wire before the junction, in hundredths: the drawing turns from the junction as from the end of
    /// the trunk that comes there (notation 2.2, #834).
    pub trunk: (i64, i64),
}

impl Branch {
    /// Its route to `to`, in hundredths, and its points in units of its frame: down (or across, from a vertical), then to the reader.
    fn turned_to(&self, to: (i64, i64)) -> Option<(Path, Path)> {
        let j = self.at;
        // A junction that the file cannot write where it is, off the grid of units, is left to the drawing.
        if (j.0 - self.origin.0) % 100 != 0 || (j.1 - self.origin.1) % 100 != 0 {
            return None;
        }
        let units = |(x, y): (i64, i64)| (crate::rerouting::unit(x - self.origin.0), crate::rerouting::unit(y - self.origin.1));
        if self.vertical {
            let x = j.0 + if to.0 >= j.0 { ACROSS } else { -ACROSS };
            Some((labcraft_diagram::simplify(vec![j, (x, j.1), (x, to.1), to]), vec![units(j), units((x, to.1))]))
        } else {
            Some((labcraft_diagram::simplify(vec![j, (j.0, to.1), to]), vec![units(j)]))
        }
    }
}

/// Where the open wire `open` starts when it is a branch (notation 2.4): its junction, as the drawing found it (#853).
fn open_branch(drawing: &Drawing, open: &crate::open::Open) -> Option<Branch> {
    let trunk = crate::open::trunk(drawing, open.group)?;
    let &at = trunk.last()?;
    let before = trunk.iter().rev().find(|&&point| point != at).copied().unwrap_or(at);
    let origin = drawing.bodies.get(open.body)?.origin;
    Some(Branch { at, vertical: before.0 == at.0, body: open.body, origin, trunk: before })
}

/// Points in hundredths, or in units.
type Path = Vec<(i64, i64)>;

/// A wire as `wire.route` names it, and its points in units of its frame.
type Route = (String, Vec<(i64, i64)>);

/// The points that one `wire.route` takes at most (commands.md 6.7).
const MOST_BENDS: usize = 256;

/// The end of a wire into `reader` as `wire.route` names it in the frame of the reader (spec 11): the input of a node,
/// an output of the function, the carry of a `next`, or for another part of a structure (`until`, `collect`, `yield`), the
/// structure; none for a value of a variadic parameter or an element of an array, which no entry names yet.
fn reader_entry(drawing: &Drawing, reader: &Port) -> Option<String> {
    if let Some(structure) = frame_of(drawing, reader) {
        let carry = reader.name.strip_prefix(structure).and_then(|part| part.strip_prefix(".next."));
        return (!structure.is_empty()).then(|| carry.map_or_else(|| structure.to_owned(), |carry| format!("{structure}.{carry}")));
    }
    let numbered = |name: &str| name.contains('.') || name.starts_with(|letter: char| letter.is_ascii_digit());
    if reader.name.split_once('.').is_some_and(|(_, name)| numbered(name)) && !reader.order {
        return None;
    }
    Some(wire_end(reader))
}

/// The structure whose frame the terminal `port` stands on, by its name; none for another terminal.
fn frame_of<'d>(drawing: &'d Drawing, port: &Port) -> Option<&'d str> {
    port.placed.filter(|_| port.frame).and_then(|placed| drawing.placed.get(placed)).map(|node| node.name.as_str())
}

/// The wires that an entry of `layout` can take for one of the value of the output `from` (spec 11), those that carry it by any of its names or
/// that bear its name, as they stay once a new one ends at `reader`: the body of each, and where its entry says that it ends. The one that ends
/// there now goes. At an output of the function, the node that gave it takes another name (notation 2.4), so those that end at that node have
/// no name of the output any more.
fn other_ends<'d>(drawing: &'d Drawing, from: usize, reader: &'d Port) -> Vec<(usize, &'d str)> {
    let value = drawing.ports.get(from).map_or("", |source| source.value.as_str());
    let carry = groups_of(drawing, from);
    let output = reader.name.strip_prefix("output ");
    let gives = move |body: usize| body == 0 || owner_of(drawing, body).is_some_and(|node| node.body == 0 && Some(node.name.as_str()) == output);
    let renamed = move |body: usize, entry: &str| {
        let end = entry.split_once(" -> ").and_then(|(_, end)| end.split('.').next());
        output.is_some() && end == output && gives(body)
    };
    let mut ends = Vec::new();
    for (index, wire) in drawing.groups.iter().enumerate().filter_map(|(index, group)| Some((index, group.wire.as_ref()?))) {
        let replaced = replaced_entry(drawing, (index, wire), reader);
        let others = wire.entries.iter().enumerate().filter(|(rank, _)| Some(*rank) != replaced).filter_map(|(_, entry)| entry.as_deref());
        for (name, end) in others.filter(|entry| !renamed(wire.body, entry)).filter_map(|entry| entry.split_once(" -> ")) {
            if name == value || carry.contains(&index) {
                ends.push((wire.body, end));
            }
        }
    }
    ends
}

/// Whether no wire of `others` ends at `end`, which then names one wire: the selector `m.0` is `m` too (commands.md 9.2).
fn is_free(others: &[(usize, &str)], end: &str) -> bool {
    others.iter().all(|(_, other)| other.strip_suffix(".0").unwrap_or(other) != end)
}

/// The entry of `wire`, the group `index`, that ends at `reader`: by where it ends, or by its name where the arms are in tabs, whose
/// terminals stand on the edge of the structure and not where the wire of each arm ends.
fn replaced_entry(drawing: &Drawing, (index, wire): (usize, &labcraft_diagram::WireOf), reader: &Port) -> Option<usize> {
    if wire.body == reader.body
        && let Some(rank) = wire.readers.iter().position(|(_, path)| path.last() == Some(&(reader.x, reader.y)))
    {
        return Some(rank);
    }
    let own = Some(format!("{} -> {}", reader.value, reader_entry(drawing, reader)?));
    (reader.group == Some(index)).then(|| wire.entries.iter().position(|entry| *entry == own)).flatten()
}

/// The structure whose frame is `body`; none for the frame of the function.
fn owner_of(drawing: &Drawing, body: usize) -> Option<&labcraft_diagram::Placed> {
    drawing.bodies.get(body)?.owner.and_then(|owner| drawing.placed.get(owner))
}

/// The input of the header of `structure` that reads `value` whole, as a command names it: the selector, or the duration of an `events`. It
/// serves as the notch of the value inside (notation 5), whose wire then ends there. None for a loop, whose inputs give a value of their own.
fn header_input<'d>(drawing: &'d Drawing, (value, structure): (&str, &str)) -> Option<&'d str> {
    let of_structure = |placed: usize| drawing.placed.get(placed).is_some_and(|node| node.name == structure);
    let loops = |placed: usize| drawing.bodies.iter().any(|body| body.owner == Some(placed) && body.looping);
    let reads = |port: &Port| port.holds == Holds::Wire && port.value == value && port.pills.is_empty() && !port.name.is_empty();
    let on_header = |port: &&Port| port.input && !port.frame && port.placed.is_some_and(|placed| of_structure(placed) && !loops(placed));
    drawing.ports.iter().filter(on_header).find(|port| reads(port)).map(|port| port.name.as_str())
}

/// The wire of `value` that crosses the edge of `structure`, as an entry names it beside those that end as `others` say (spec 11): by its input
/// when the value reaches the structure by another wire too, a carry, that of a second name, or one inside that ends at the structure itself, as a `yield` does and as
/// the new one does when it `ends_there`. None where the file holds no such entry: for the
/// selector beside a wire that ends at the structure itself, since its input is a place; and for a notifier that an `events` waits on or the
/// duration of its `timeout`, which `check` does not tell from the same value read inside.
fn crossing_entry(drawing: &Drawing, others: &[(usize, &str)], (value, structure): (&str, &str), ends_there: bool) -> Option<String> {
    let whole = format!("{value} -> {structure}");
    let inside = |body: usize| owner_of(drawing, body).is_some_and(|node| node.name == structure);
    let ends_inside = ends_there || others.iter().any(|&(body, end)| end == structure && inside(body));
    if let Some(input) = header_input(drawing, (value, structure)) {
        return (input == structure && !ends_inside).then_some(whole);
    }
    // No command names the terminal of a notifier, which its wire tells.
    let source = format!("{whole}.source.{value}");
    if drawing.groups.iter().filter_map(|group| group.wire.as_ref()).any(|wire| wire.arm_sources.iter().flatten().any(|name| *name == source)) {
        return None;
    }
    let crossing = format!("{whole}.{value}");
    let another =
        |end: &str| end.strip_prefix(structure).and_then(|rest| rest.strip_prefix('.')).is_some_and(|input| input != value && !input.contains('.'));
    let by_input = ends_inside || others.iter().any(|&(_, end)| another(end));
    Some(if by_input { crossing } else { whole })
}

/// The other terminal of the square of `port` on the edge of a loop (notation 5): that of the frame of the loop for that of
/// the loop, and the reverse; none when no command wires one of them.
fn facing(drawing: &Drawing, port: usize) -> Option<usize> {
    let other = drawing.ports.get(port).filter(|found| !found.name.is_empty())?.facing?;
    drawing.ports.get(other).filter(|other| !other.name.is_empty()).map(|_| other)
}

/// The terminal `port` when a command names it, else the other one of its square on the edge of a loop when one names that.
pub(crate) fn named_of_its_square(drawing: &Drawing, port: usize) -> Option<usize> {
    let named = |at: &usize| drawing.ports.get(*at).is_some_and(|found| !found.name.is_empty());
    Some(port).filter(named).or_else(|| drawing.ports.get(port)?.facing.filter(named))
}

/// Whether `new`, on another drawing, is named as the terminal `old` was: by its name, or for a `collect` or a `last` that its line
/// names, which another line can have since, by its part.
pub(crate) fn named_as(old: &Port, new: &Port) -> bool {
    if old.name.starts_with('@') && !old.part.is_empty() { new.part == old.part } else { !old.name.is_empty() && new.name == old.name }
}

/// Whether the terminals `a` and `b` are the two of one square of a loop, or are the same one.
pub(crate) fn at_one_point(drawing: &Drawing, a: usize, b: usize) -> bool {
    a == b || facing(drawing, a) == Some(b)
}

/// Of `port` and the terminal on the other side of its square, the one that makes a terminal of the function on its edge at `at`, within `reach`, in
/// units: a `next`, not the output of its loop, on the left edge. None on no edge, when neither does, and where the left edge of a structure, which that
/// output goes into, is nearer.
fn terminal_for_the_edge(drawing: &Drawing, port: usize, (at, reach): (Pos2, f32), visible: &dyn Fn(Option<usize>) -> bool) -> Option<usize> {
    let other = facing(drawing, port)?;
    let input = crate::signature::function_edge(drawing, at, reach)?;
    let away = |x: f32| (at.x - x).abs();
    let structures = drawing.placed.iter().filter(|node| !node.holds.is_empty() && visible(arm_around(drawing, node)));
    let nearest = entering::nearest_edge(structures.map(|node| ((), node)), |node| node.x, (at, reach));
    let (left, ..) = crate::signature::function_frame(drawing)?;
    if input && nearest.is_some_and(|(_, node)| away(node.x as f32 / 100.0) <= away(left)) {
        return None;
    }
    [port, other].into_iter().find(|&index| drawing.ports.get(index).is_some_and(|found| found.input == input && crate::signature::makes(found)))
}

/// Of `port` and the terminal on the other side of its square, the one on the side of the frame where `at` is.
fn terminal_on_the_side_of(drawing: &Drawing, port: usize, at: Pos2) -> Option<usize> {
    let other = facing(drawing, port)?;
    let of_the_frame = |index: usize| drawing.ports.get(index).filter(|found| found.frame);
    let frame = drawing.bodies.get(of_the_frame(port).or_else(|| of_the_frame(other))?.body)?.frame;
    let inside = crate::fields::units(frame).contains(at);
    Some(if of_the_frame(port).is_some() == inside { port } else { other })
}

/// How far a branch from a vertical goes across before it turns to its reader, in hundredths *(proposed)*.
const ACROSS: i64 = 1_600;

/// What a drop would do, the modifiers and the settings counted (notation 2.4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Drop {
    /// `through`: how each loop that the wire leaves takes the value out, `carry` or `collect`, from the inside out.
    Wire {
        replace: bool,
        accept_mismatch: bool,
        through: Vec<&'static str>,
    },
    /// A wire of a struct on an input that does not take it, where these fields of it fit, by their paths (notation 2.7,
    /// "A field of a struct"): one is written at once, several open the list.
    Field {
        replace: bool,
        offers: Fits,
    },
    Refused(Refusal),
}

/// The settings and the modifiers that a drop reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Rules {
    /// "Replace only with Alt" is on.
    pub replace_with_alt: bool,
    /// "Accept it" is on: a wire of the wrong type is written, and `check` gives `LC3001`.
    pub accept_mismatch: bool,
    /// Alt is down.
    pub alt: bool,
}

impl Rules {
    /// Whether a wire that `replaces` what an input holds waits for Alt.
    pub fn needs_alt(self, replaces: bool) -> bool {
        replaces && self.replace_with_alt && !self.alt
    }
}

impl Wiring {
    /// A wire from the port `from`; none from a port that no command wires yet.
    pub fn new(drawing: &Drawing, from: usize, at: Pos2, state: State) -> Option<Wiring> {
        let start = drawing.ports.get(from).filter(|port| !port.name.is_empty())?;
        let verdicts = wiring(drawing, from);
        let holes = if start.input { HashMap::new() } else { filled_as(drawing) };
        let field_fits = offered_fields(drawing, start, &verdicts, &holes);
        Some(Wiring {
            from,
            taken: Taken::Nothing,
            verdicts,
            at,
            over: None,
            notch: None,
            start: None,
            state,
            asked_at: None,
            branch: None,
            bends: Vec::new(),
            pointer: false,
            open: None,
            bent: false,
            field: None,
            field_fits,
            entry: None,
            exit: None,
            entrances: OnceCell::new(),
            asks: None,
            made: OnceCell::new(),
            askable: OnceCell::new(),
            inlets: OnceCell::new(),
            holes,
        })
    }

    /// The pointer leads it to `at`, in units. Started at a square of a loop, which has a terminal on each side, as the `↻` of a
    /// carry, the wire is that of the side the pointer is on: inside the frame, the value that the body reads or gives;
    /// outside, the terminal of the structure (notation 2.6; decision of the owner, 2026-12-19, #741). Its first bend
    /// settles it. The terminals of the frame are by its edge, and take a drop a little past it: there, the wire stays what
    /// it was. The terminal under the pointer is found again, at the zoom `zoom`.
    pub fn lead(&mut self, drawing: &Drawing, at: Pos2, zoom: f32, visible: &dyn Fn(Option<usize>) -> bool) {
        self.led(drawing, at, zoom, visible);
        let reach = (6.0 / zoom).max(4.0);
        self.entry = self.find_entry(drawing, reach, visible);
        if let Some(entry) = &self.entry {
            self.notch = entry.end(drawing);
        }
        self.exit = self.find_exit(drawing, reach, visible);
        if let Some(exit) = self.exit {
            self.notch = Some(exit - Vec2::new(entering::terminal_at(), 0.0));
        }
        let of_a_structure = self.find_asks(drawing, reach, visible);
        let making = self.find_making(drawing, reach, visible, of_a_structure.as_ref());
        if making.is_some() {
            (self.entry, self.exit, self.notch) = (None, None, None);
        }
        self.asks = making.map(Asks::Function).or(of_a_structure);
    }

    /// Whether it is a new wire of a whole value: not one taken, a branch, an open wire taken up, nor a field.
    fn is_plain(&self) -> bool {
        self.taken == Taken::Nothing && self.branch.is_none() && self.open.is_none() && self.field.is_none()
    }

    /// The edge of the function under the pointer, where a new wire from a terminal of a node makes a terminal of the function. Not beside a terminal,
    /// which takes the wire first, nor where the edge of a structure, `asked` or one that the value goes through, is nearer.
    fn find_making(&self, drawing: &Drawing, reach: f32, visible: &dyn Fn(Option<usize>) -> bool, asked: Option<&Asks>) -> Option<Making> {
        let input = drawing.ports.get(self.from)?.input;
        if self.over.is_some() || !self.is_plain() || crate::signature::function_edge(drawing, self.at, reach) != Some(input) {
            return None;
        }
        let ty = self.made.get_or_init(|| crate::signature::made_by_wire(drawing, self.from)).as_ref()?;
        let making = function_edge::over(drawing, input, ty, self.at)?;
        let goes_out = self.carried(drawing).and_then(|carried| crate::parts::out_edge(drawing, carried, false, visible));
        let of_a_structure = [
            asked.map(|asks| asks.away(self.at)),
            self.entry.as_ref().map(|entry| (self.at.x - entry.at.x).abs()),
            goes_out.filter(|edge| edge.holds(self.at, reach)).map(|edge| edge.away(self.at)),
        ];
        of_a_structure.into_iter().flatten().all(|away| making.away(self.at) < away).then_some(making)
    }

    /// Ends the wire on the square that it asks of a structure or of the function, which Alt changes under a pointer that stays still.
    pub fn end_on_the_square(&mut self, drawing: &Drawing, rules: Rules) {
        if let Some((asks, input)) = self.asks.as_ref().zip(drawing.ports.get(self.from)).filter(|_| self.state != State::Asked) {
            self.notch = asks.end(input, rules);
        }
    }

    /// The edge of a structure under the pointer that a new wire from an input asks for its value: the right edge of one outside, for an output, or the
    /// left edge of one around, for an input. Not beside a terminal, which takes the wire first.
    fn find_asks(&self, drawing: &Drawing, reach: f32, visible: &dyn Fn(Option<usize>) -> bool) -> Option<Asks> {
        let input = drawing.ports.get(self.from).filter(|port| port.input)?;
        if self.over.is_some() || self.taken != Taken::Nothing {
            return None;
        }
        let asking = asking::under(drawing, self.askable.get_or_init(|| exits(drawing, self.from)), input, (self.at, reach), visible);
        let inward = inward::under(drawing, self.inlets.get_or_init(|| inlets(drawing, self.from)), (self.at, reach), visible);
        Asks::nearer(self.at, asking, inward)
    }

    /// The left edge of a structure under the pointer, within `reach`, that a new wire from an output, or a branch, can go to; not beside a
    /// terminal, which takes the wire first.
    fn find_entry(&self, drawing: &Drawing, reach: f32, visible: &dyn Fn(Option<usize>) -> bool) -> Option<Entry> {
        let source = drawing.ports.get(self.from).filter(|port| !port.input)?;
        if self.over.is_some() || self.taken != Taken::Nothing || self.open.is_some() || self.field.is_some() {
            return None;
        }
        let entry = entering::under(drawing, self.entrances.get_or_init(|| entrances(drawing, self.from)), source, (self.at, reach), visible)?;
        // Not the square that it starts from.
        (entry.end(drawing).is_none() || entry.end(drawing) != self.start).then_some(entry)
    }

    /// What it carries out of its first end.
    pub fn carried<'a>(&'a self, drawing: &'a Drawing) -> Option<crate::parts::Carried<'a>> {
        Some((drawing.ports.get(self.from)?, self.field.as_ref().map(|field| field.path.as_str())))
    }

    /// The square that a new wire would make on the right edge of a structure under the pointer; not beside a terminal nor on a left edge, which take
    /// the wire first.
    fn find_exit(&self, drawing: &Drawing, reach: f32, visible: &dyn Fn(Option<usize>) -> bool) -> Option<Pos2> {
        let free = self.over.is_none() && self.entry.is_none() && self.open.is_none();
        if !free || self.taken != Taken::Nothing || self.branch.is_some() {
            return None;
        }
        crate::parts::exit(drawing, self.carried(drawing)?, self.at, reach, visible)
    }

    /// What a drop on the left edge under the pointer asks, and how many bends it leaves out; none on no edge, and where nothing is written.
    pub fn enter(&self, drawing: &Drawing, alt: bool) -> Option<(crate::Intent, usize)> {
        let (entry, source) = (self.entry.as_ref()?, drawing.ports.get(self.from)?);
        let node = drawing.placed.get(entry.entrance.structure)?;
        let structure = node.name.clone();
        match entry.does(alt) {
            // Its element has a name that the command gives: no route names the wire yet.
            Does::Clause => Some((crate::Intent::AddClause { structure, over: Some(source.name.clone()) }, self.bends.len())),
            Does::Notch => {
                let (via, left_out) = match self.branch_into(drawing, node.body) {
                    Some((_, via)) => (via, 0),
                    None => self.via_in(node.body),
                };
                Some((crate::Intent::Enter { from: start_name(drawing, source), structure, y: entry.y, via }, left_out))
            }
            Does::Already(_) | Does::Refused(_) => None,
        }
    }

    /// The route of a branch without bends to the left edge under the pointer, in the frame `body` of its junction, as [`Self::branch_route`]
    /// gives that to an input.
    fn branch_into(&self, drawing: &Drawing, body: usize) -> Option<(Path, Path)> {
        let end = self.entry.as_ref()?.end(drawing)?;
        let branch = self.branch.filter(|branch| branch.body == body && self.bends.is_empty())?;
        branch.turned_to(hundredths(end))
    }

    /// [`Wiring::lead`], but for the left edge of a structure.
    fn led(&mut self, drawing: &Drawing, at: Pos2, zoom: f32, visible: &dyn Fn(Option<usize>) -> bool) {
        self.at = at;
        self.find_over(drawing, (10.0 / zoom).max(SNAP), visible);
        if !self.is_plain() || self.start.is_some() || !self.bends.is_empty() {
            return;
        }
        let reach = (6.0 / zoom).max(4.0);
        let for_the_edge = terminal_for_the_edge(drawing, self.from, (at, reach), visible).filter(|_| self.over.is_none());
        let from = for_the_edge.or_else(|| terminal_on_the_side_of(drawing, self.from, at));
        let Some(from) = from.filter(|&from| from != self.from) else { return };
        let Some(start) = drawing.ports.get(self.from) else { return };
        let ends_there = self.over.is_some_and(|over| {
            let of_its_frame = drawing.ports.get(over).is_some_and(|found| found.placed == start.placed && found.frame == start.frame);
            of_its_frame || matches!(self.verdicts.get(over), Some(Some(Verdict::Takes { .. })))
        });
        if ends_there || crate::parts::edge_drop(drawing, (start, None), at, reach, false, visible).is_some() {
            return;
        }
        if let Some(other) = Wiring::new(drawing, from, at, self.state) {
            *self = Wiring { asked_at: self.asked_at, pointer: self.pointer, bent: self.bent, ..other };
            self.find_over(drawing, (10.0 / zoom).max(SNAP), visible);
        }
    }

    /// A wire by clicks from the field `field` of the value of the output `from`: "Take a field ▸" (notation 2.7, "A field of
    /// a struct").
    pub fn field(drawing: &Drawing, from: usize, field: FieldOf, at: Pos2) -> Option<Wiring> {
        let mut wiring = Wiring::new(drawing, from, at, State::Clicks)?;
        wiring.verdicts = field_wiring(drawing, from, &field);
        wiring.field = Some(field);
        wiring.field_fits.clear();
        Some(wiring)
    }

    /// The open wire `open` taken up again by its end (notation 2.7): from the terminal of its value, its bends kept.
    pub fn open(drawing: &Drawing, open: &crate::open::Open, at: Pos2, state: State) -> Option<Wiring> {
        let from = crate::open::source(drawing, open)?;
        let mut wiring = Wiring::new(drawing, from, at, state)?;
        let origin = drawing.bodies.get(open.body)?.origin;
        // A branch starts at its junction, its first bend, as the drawing draws it (notation 2.4, #853).
        wiring.branch = open_branch(drawing, open);
        wiring.bends = open
            .via
            .iter()
            .skip(usize::from(wiring.branch.is_some()))
            .map(|&via| Bend { body: open.body, via, at: unit((origin.0 + via.0 * 100, origin.1 + via.1 * 100)) })
            .collect();
        wiring.open = Some(open.clone());
        Some(wiring)
    }

    /// The same wire over a new drawing, as `again` is rebuilt there: an open branch taken up again keeps its junction,
    /// found again on the new drawing, or as its first bend when it no longer lies on a wire of its value (#853).
    pub(crate) fn branch_again(&mut self, before: &Wiring, drawing: &Drawing) {
        let Some(open) = &self.open else { return };
        self.branch = open_branch(drawing, open);
        if self.branch.is_none()
            && let Some(branch) = before.branch
            && let Some(via) = before.junction_in(branch.body)
        {
            self.bends.insert(0, Bend { body: branch.body, via, at: unit(branch.at) });
        }
    }

    /// The wire left open at `at`, in units of the frame of `body` (notation 2.7, "An open wire"): its bends in the frame
    /// of its value, and how many lie elsewhere, which are left out. Refused, with the reason, from an input, or with its
    /// end outside the frame of its value: a loop would have to choose between a `last` and a `collect` without knowing
    /// what reads it.
    pub fn leave(&self, drawing: &Drawing, body: usize, at: (i64, i64)) -> Result<(crate::Leave, usize), Said> {
        let start = drawing.ports.get(self.from).ok_or_else(|| Said::as_it_is(String::new()))?;
        if start.input {
            return Err(says!("A wire drawn back from an input is not left open: its input is a hole already"));
        }
        if body != start.body {
            return Err(says!("An open wire stays in the frame of its value: end it on a terminal to take it further"));
        }
        // A value that a frame gives its body is named in that body; another, as `wire.connect` names it.
        let within = if start.frame && start.placed.is_some() {
            crate::frames::in_frame_of(drawing, start.body).ok_or_else(|| says!("Its structure has no name that a command gives"))?
        } else {
            crate::InFrame::default()
        };
        let (via, left_out) = self.via_in(start.body);
        let moved = self.open.as_ref().map(|open| open.end.clone());
        Ok((crate::Leave { from: start_name(drawing, start), within, at, via, moved }, left_out))
    }

    /// The points of the wire in the frame `body`, its junction first, and how many bends are left out: those of the other frames, and those that
    /// one entry of `layout` cannot hold.
    fn via_in(&self, body: usize) -> (Path, usize) {
        let mut via: Path = self.junction_in(body).into_iter().collect();
        via.extend(self.bends.iter().filter(|bend| bend.body == body).map(|bend| bend.via));
        let mut left_out = self.bends.iter().filter(|bend| bend.body != body).count();
        if via.len() > MOST_BENDS {
            left_out += via.len() - MOST_BENDS;
            via.truncate(MOST_BENDS);
        }
        (via, left_out)
    }

    /// A drag from the pill of the inline constant of the input `from`, whose box is `pill` in units (notation 2.6).
    pub fn constant(drawing: &Drawing, from: usize, pill: egui::Rect, at: Pos2) -> Option<Wiring> {
        let port = drawing.ports.get(from)?;
        if !crate::fields::lifts_constant(drawing, port) || port.literal.is_empty() || !matches!(port.holds, Holds::Constant(_)) {
            return None;
        }
        // The named constant goes in the frame of its node, which a command must name (commands.md 9.2).
        crate::frames::in_frame_of(drawing, port.body)?;
        let taken = Taken::Constant { corner: hundredths(pill.min), start: hundredths(pill.right_center()) };
        Some(Wiring {
            from,
            taken,
            verdicts: constant_wiring(drawing, from),
            at,
            over: None,
            notch: None,
            start: None,
            state: State::Dragging,
            asked_at: None,
            branch: None,
            bends: Vec::new(),
            pointer: false,
            open: None,
            bent: false,
            field: None,
            field_fits: Vec::new(),
            entry: None,
            exit: None,
            entrances: OnceCell::new(),
            asks: None,
            made: OnceCell::new(),
            askable: OnceCell::new(),
            inlets: OnceCell::new(),
            holes: HashMap::new(),
        })
    }

    /// Ctrl and a drag on a wired terminal: the end of its wire (an input), or every wire of its value (an output).
    pub fn taking(drawing: &Drawing, from: usize, at: Pos2) -> Option<Wiring> {
        let port = drawing.ports.get(from)?;
        if port.input {
            // The output of its wire: the one of its value that the input sees.
            if port.holds != Holds::Wire || port.name.is_empty() {
                return None;
            }
            let source = source_of(drawing, port)?;
            return Some(Wiring {
                from: source,
                taken: Taken::Input(from),
                verdicts: wiring(drawing, source),
                at,
                over: None,
                notch: None,
                start: None,
                state: State::Dragging,
                asked_at: None,
                branch: None,
                bends: Vec::new(),
                pointer: false,
                open: None,
                bent: false,
                field: None,
                field_fits: Vec::new(),
                entry: None,
                exit: None,
                entrances: OnceCell::new(),
                asks: None,
                made: OnceCell::new(),
                askable: OnceCell::new(),
                inlets: OnceCell::new(),
                holes: filled_as(drawing),
            });
        }
        let named = |at: &usize| drawing.ports.get(*at).is_some_and(|reader| !reader.name.is_empty());
        let readers: Vec<usize> = readers_of(drawing, from).filter(named).collect();
        if readers.is_empty() {
            return None;
        }
        // Another output takes them when each of them would take it.
        let mut verdicts: Vec<Option<Verdict>> = vec![None; drawing.ports.len()];
        for (at, candidate) in drawing.ports.iter().enumerate() {
            if candidate.input || at == from || candidate.name.is_empty() {
                continue;
            }
            if let Some(slot) = verdicts.get_mut(at) {
                *slot = Some(Verdict::Takes { replaces: true, exits: Vec::new() });
            }
        }
        for &reader in &readers {
            for (at, verdict) in wiring(drawing, reader).into_iter().enumerate() {
                // A reader that the new output would reach only out of a loop: Ctrl and a drag takes no value out.
                let verdict = match verdict {
                    Some(Verdict::Takes { exits, .. }) if !exits.is_empty() => Some(out_by_ctrl()),
                    other => other,
                };
                if let (Some(Verdict::Refused { .. }), Some(slot)) = (&verdict, verdicts.get_mut(at))
                    && matches!(slot, Some(Verdict::Takes { .. }))
                {
                    *slot = verdict;
                }
            }
        }
        Some(Wiring {
            from,
            taken: Taken::Readers(readers),
            verdicts,
            at,
            over: None,
            notch: None,
            start: None,
            state: State::Dragging,
            asked_at: None,
            branch: None,
            bends: Vec::new(),
            pointer: false,
            open: None,
            bent: false,
            field: None,
            field_fits: Vec::new(),
            entry: None,
            exit: None,
            entrances: OnceCell::new(),
            asks: None,
            made: OnceCell::new(),
            askable: OnceCell::new(),
            inlets: OnceCell::new(),
            holes: HashMap::new(),
        })
    }

    /// A drag on the wire of `group` that starts a branch (with the modifier, or plain on `branch`, notation 2.6),
    /// pressed at `at` within `reach` units of it (notation 2.5): a branch of its value, from the nearest point of the
    /// grid of 8 on the wire. None for a value that no command wires from.
    pub fn branch(drawing: &Drawing, group: usize, at: Pos2, reach: f32) -> Option<Wiring> {
        Wiring::branch_from(drawing, source_of_group(drawing, group)?, group, at, reach)
    }

    /// [`Wiring::branch`], the value of the wire given by the terminal `source`.
    fn branch_from(drawing: &Drawing, source: usize, group: usize, at: Pos2, reach: f32) -> Option<Wiring> {
        let wire = drawing.groups.get(group)?.wire.as_ref()?;
        let origin = drawing.bodies.get(wire.body)?.origin;
        let point = hundredths(at);
        let reach = (reach * 100.0).round() as i64;
        let snap = |value: i64, start: i64, low: i64, high: i64| {
            let snapped = crate::rerouting::snap(value, start);
            if snapped < low {
                snapped + crate::rerouting::GRID
            } else if snapped > high {
                snapped - crate::rerouting::GRID
            } else {
                snapped
            }
        };
        let mut best: Option<(i64, Branch)> = None;
        for (_, path) in &wire.readers {
            for pair in path.windows(2) {
                let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
                let vertical = a.0 == b.0;
                let (low, high) = if vertical { (a.1.min(b.1), a.1.max(b.1)) } else { (a.0.min(b.0), a.0.max(b.0)) };
                let (along, across, line, start) = if vertical { (point.1, point.0, a.0, origin.1) } else { (point.0, point.1, a.1, origin.0) };
                if along < low - reach || along > high + reach {
                    continue;
                }
                let distance = (across - line).abs();
                if distance > reach {
                    continue;
                }
                let on = snap(along.clamp(low, high), start, low, high);
                if on < low || on > high {
                    continue;
                }
                let at = if vertical { (line, on) } else { (on, line) };
                if best.is_none_or(|(nearest, _)| distance < nearest) {
                    // The point of the wire before the junction, as the drawing takes the wire up to it: along the first of
                    // its readers that holds the junction (`prefix_to`).
                    let trunk = wire
                        .readers
                        .iter()
                        .find_map(|(_, path)| labcraft_diagram::prefix_to(path, at))
                        .and_then(|prefix| prefix.iter().rev().nth(1).copied())
                        .unwrap_or(at);
                    best = Some((distance, Branch { at, vertical, body: wire.body, origin, trunk }));
                }
            }
        }
        let (_, branch) = best?;
        let mut wiring = Wiring::new(drawing, source, unit(branch.at), State::Dragging)?;
        wiring.branch = Some(branch);
        Some(wiring)
    }

    /// The route that a branch takes to `input`, in hundredths, and its points in units of its frame: down (or across,
    /// from a vertical) from its junction, then to the reader, as the drawing routes a wire through them (notation 2.2).
    /// None but for a branch to an input of its own body, whose wire has a name of its own (spec 11); the others take their junction
    /// automatically.
    fn branch_route(&self, drawing: &Drawing, input: &Port) -> Option<(String, Path, Path)> {
        let branch = self.branch?;
        // An input that no command names has no route to write.
        if input.body != branch.body || !input.input || input.name.is_empty() || input.name.starts_with("output ") {
            return None;
        }
        let end = reader_entry(drawing, input)?;
        if !is_free(&other_ends(drawing, self.from, input), &end) {
            return None;
        }
        // None from an output without a name, which the command names.
        let value = drawing.ports.get(self.from).map(|port| port.value.as_str()).filter(|value| !value.is_empty())?;
        let name = format!("{value} -> {end}");
        let (path, via) = branch.turned_to((input.x, input.y))?;
        Some((name, path, via))
    }

    /// The paths of the wire as it is drawn now, in units: square from its start to the pointer, or to the terminal it
    /// snaps to; a branch snapped to an input of its body, by the route its points will give it.
    pub fn paths(&self, drawing: &Drawing) -> Vec<Vec<Pos2>> {
        // Bends clicked after the junction give the routes of the drop, as `intent` writes them.
        if self.bends.is_empty()
            && let Some(input) = self.over.and_then(|over| drawing.ports.get(over))
            && let Some((_, path, _)) = self.branch_route(drawing, input)
        {
            return vec![path.into_iter().map(unit).collect()];
        }
        if let Some(branch) = self.branch
            && let Some((path, _)) = self.branch_into(drawing, branch.body)
        {
            return vec![path.into_iter().map(unit).collect()];
        }
        // A wire by clicks, or with bends: as the drawing will route it (notation 2.2), from its value across then down to
        // the first bend, from a bend to the next by the corner that the drawing takes there (#685, #834), and from the last
        // down to the height of its reader, then across to it. The pointer, on no terminal, is the next bend it would make,
        // so that a click changes nothing of what shows (decisions of the owner, 2026-12-17).
        let free = self.over.is_none() && self.notch.is_none() && self.state == State::Clicks;
        if (free || !self.bends.is_empty())
            && let Some(start) = drawing.ports.get(self.from)
        {
            let first = hundredths(self.branch.map_or_else(|| self.start.unwrap_or(centre(start)), |branch| unit(branch.at)));
            let end = hundredths(self.end(drawing));
            // In the order of the wire, from its value to its reader: from the pointer (or the output it snaps to) to the
            // input, back from an input.
            let mut bends: Vec<(usize, (i64, i64))> = self.bends.iter().map(|bend| (bend.body, hundredths(bend.at))).collect();
            let (from, to) = if start.input {
                bends.reverse();
                (end, first)
            } else {
                (first, end)
            };
            // A branch turns from its junction as from the end of its trunk, which the preview does not draw again.
            let trunk = self.branch.filter(|branch| branch.trunk != branch.at).map(|branch| branch.trunk);
            let mut points: Vec<(i64, i64)> = trunk.into_iter().chain([from]).collect();
            // The wire leaves its value across; a branch leaves its junction, which is a bend (notation 2.4), and the
            // pointer back from an input is a bend before the first. The walls of each body, read once.
            let leaves = self.branch.is_none() && !(start.input && free);
            let mut walls: Vec<(usize, labcraft_diagram::Walls)> = Vec::new();
            let mut turn = |body: usize, points: &mut Vec<(i64, i64)>, to: (i64, i64)| {
                let at = walls.iter().position(|(of, _)| *of == body).unwrap_or_else(|| {
                    walls.push((body, labcraft_diagram::Walls::of(drawing, body)));
                    walls.len() - 1
                });
                if let Some((_, found)) = walls.get_mut(at) {
                    found.turn(points, to);
                }
            };
            for (rank, &(body, bend)) in bends.iter().enumerate() {
                if leaves && rank == 0 {
                    labcraft_diagram::through_points(&mut points, [&bend]);
                } else {
                    turn(body, &mut points, bend);
                }
            }
            if free && !start.input {
                let body = bends.last().map(|&(body, _)| body).or(self.branch.map(|branch| branch.body)).unwrap_or(start.body);
                if leaves && bends.is_empty() {
                    labcraft_diagram::through_points(&mut points, [&end]);
                } else {
                    turn(body, &mut points, end);
                }
            } else {
                down_then_across(&mut points, to);
            }
            points.drain(..usize::from(trunk.is_some()).min(points.len()));
            // A bend stays where the wire turns back at it, as the drawing keeps it (notation 2.2, #679).
            let kept: Vec<(i64, i64)> = bends.iter().map(|&(_, bend)| bend).collect();
            return vec![labcraft_diagram::simplify_keeping(points, &kept).into_iter().map(unit).collect()];
        }
        self.ends(drawing).into_iter().map(|(from, to)| route(from, to)).collect()
    }

    /// A bend clicked at `at`, in the frame of `body`, `via` its point in units of that frame on its grid of 8.
    pub fn bend(&mut self, drawing: &Drawing, body: usize, via: (i64, i64)) {
        let origin = drawing.bodies.get(body).map_or((0, 0), |found| found.origin);
        let at = unit((origin.0 + via.0 * 100, origin.1 + via.1 * 100));
        self.bends.push(Bend { body, via, at });
    }

    /// The `wire.route` that the bends make once the wire reaches `port` (commands.md 9.11, "A wire with bends"), each wire
    /// as `wire.route` names it in its frame (spec 11), and how many bends are left out (decision of the owner, 2026-12-17).
    /// A wire that leaves a loop (`through`) keeps none: past its passage, its value has a name that the command gives.
    pub fn routes(&self, drawing: &Drawing, port: usize, through: &[&str]) -> (Vec<Route>, usize) {
        let (Some(start), Some(end)) = (drawing.ports.get(self.from), drawing.ports.get(port)) else { return (Vec::new(), self.bends.len()) };
        // The wires of a hole keep their own routes.
        if self.holes.contains_key(&port) {
            return (Vec::new(), self.bends.len());
        }
        let (source, reader) = if start.input { (end, start) } else { (start, end) };
        // An output without a name gets one from the command: the drawing cannot name its wire.
        if source.value.is_empty() {
            return (Vec::new(), self.bends.len());
        }
        // Out of a loop, the wire in the frame of its value goes to the loop, which names it (`value -> loop`); past its
        // passage, its value has a name that the command gives: those bends are left out.
        let (frames, mut left_out) = if through.is_empty() {
            self.frames(drawing, source.body, reader.body)
        } else {
            // The loop that gave the output reached leaves its name to it, and takes another one that the command gives (notation 2.4).
            let renamed = |owner: &labcraft_diagram::Placed| owner.body == 0 && reader.name.strip_prefix("output ") == Some(owner.name.as_str());
            let owner = owner_of(drawing, source.body);
            let (frames, left_out) = self.frames(drawing, source.body, source.body);
            match owner.filter(|owner| !owner.name.is_empty() && !renamed(owner)) {
                Some(owner) => (frames.into_iter().map(|(_, via)| (Some(owner.name.clone()), via)).collect(), left_out),
                None => (Vec::new(), self.bends.len()),
            }
        };
        let others = other_ends(drawing, if start.input { port } else { self.from }, reader);
        let mut routes: Vec<Route> = Vec::new();
        let end = reader_entry(drawing, reader);
        for (into, mut via) in frames {
            let name = match into {
                Some(structure) if through.is_empty() => {
                    let ends_there = frame_of(drawing, reader) == Some(structure.as_str());
                    crossing_entry(drawing, &others, (&source.value, &structure), ends_there)
                }
                // None where a `last` or a `collect` of the loop takes that value already: both wires would bear that name.
                Some(structure) => is_free(&others, &structure).then(|| format!("{} -> {structure}", source.value)),
                // None for a reader that `wire.route` cannot name: a value of a variadic parameter, or one of several wires of one name, as
                // the `yield` of a value that another arm yields too (spec 11).
                None => end.as_ref().filter(|end| is_free(&others, end)).map(|end| format!("{} -> {end}", source.value)),
            };
            let Some(name) = name else {
                left_out += via.len();
                continue;
            };
            // `wire.route` takes 256 points at most (commands.md 6.7).
            if via.len() > MOST_BENDS {
                left_out += via.len() - MOST_BENDS;
                via.truncate(MOST_BENDS);
            }
            routes.push((name, via));
        }
        // Two frames that name the wire alike (a wire into a structure whose part it reaches, `x -> y` outside and inside):
        // the frame of the reader keeps its bends, the other leaves them out.
        let mut kept: Vec<Route> = Vec::new();
        for route in routes.into_iter().rev() {
            if kept.iter().any(|(name, _)| *name == route.0) {
                left_out += route.1.len();
            } else {
                kept.push(route);
            }
        }
        kept.reverse();
        (kept, left_out)
    }

    /// The bends of a wire from a value in the frame of `source` to a reader in the frame of `reader`, by frame from the
    /// value down to the reader, each with the structure that the wire goes into from that frame, none in the frame of
    /// the reader; and how many lie in a frame that it does not cross, which are left out. A frame of a structure that a
    /// command cannot name keeps none.
    pub fn frames(&self, drawing: &Drawing, source: usize, reader: usize) -> (Vec<crate::quick::FrameBends>, usize) {
        if self.bends.is_empty() { (Vec::new(), 0) } else { self.frames_crossed(drawing, source, reader) }
    }

    /// [`Wiring::frames`], of a branch without bends too: its junction is then its one point.
    fn frames_crossed(&self, drawing: &Drawing, source: usize, reader: usize) -> (Vec<crate::quick::FrameBends>, usize) {
        // In the order of the wire, from its value to its reader.
        let mut bends: Vec<Bend> = self.bends.clone();
        if drawing.ports.get(self.from).is_some_and(|start| start.input) {
            bends.reverse();
        }
        // Each frame crossed, with the structure the wire goes into from there; none in the frame of the reader, and a
        // frame whose structure has no name that a command gives cannot be named.
        let mut crossed: Vec<(usize, Option<Option<String>>)> = Vec::new();
        let mut body = reader;
        let mut into: Option<Option<String>> = Some(None);
        for _ in 0..=drawing.bodies.len() {
            crossed.push((body, into.clone()));
            if body == source {
                break;
            }
            let Some(owner) = drawing.bodies.get(body).and_then(|found| found.owner).and_then(|owner| drawing.placed.get(owner)) else { break };
            into = (!owner.name.is_empty()).then(|| Some(owner.name.clone()));
            body = owner.body;
        }
        if crossed.last().is_none_or(|(body, _)| *body != source) {
            crossed.clear();
        }
        let mut frames = Vec::new();
        for (body, into) in crossed.iter().rev() {
            let Some(into) = into else { continue };
            let mut via: Vec<(i64, i64)> = bends.iter().filter(|bend| bend.body == *body).map(|bend| bend.via).collect();
            // A branch starts at its junction, its first point (notation 2.4), whether or not its frame has bends.
            if let Some(junction) = self.junction_in(*body) {
                via.insert(0, junction);
            }
            if !via.is_empty() {
                frames.push((into.clone(), via));
            }
        }
        let kept = |bend: &Bend| crossed.iter().any(|(body, into)| *body == bend.body && into.is_some());
        let left_out = bends.iter().filter(|bend| !kept(bend)).count();
        (frames, left_out)
    }

    /// The start of a branch of the wire of `group` at `at`, whose value the terminal `source` gives, to a node that comes in
    /// the frame `reader`, as [`Wiring::start_to`] gives it. None where no branch starts.
    pub fn start_of_branch(drawing: &Drawing, source: usize, group: usize, at: Pos2, reach: f32, reader: usize) -> Option<crate::quick::FrameBends> {
        Wiring::branch_from(drawing, source, group, at, reach)?.start_to(drawing, group, reader)
    }

    /// The start of this wire, a branch of the wire of `group`, to a node that comes in the frame `reader`: the wire that
    /// `wire.route` names in the frame of the junction, and its points, the junction, then across from a vertical toward the
    /// pointer, as [`Wiring::branch_route`] goes. None for a wire that is no branch, and for a structure that the value
    /// enters already: that wire has its own route.
    pub fn start_to(&self, drawing: &Drawing, group: usize, reader: usize) -> Option<crate::quick::FrameBends> {
        let (branch, wire) = (self.branch?, drawing.groups.get(group)?.wire.as_ref()?);
        let (into, mut via) = self.frames_crossed(drawing, branch.body, reader).0.pop()?;
        if let Some(structure) = &into {
            // By any of its inputs: `k -> y` names the edge that `k` crosses, `k -> y.k`, and a carry `k -> y.acc` too.
            let entry = format!("{} -> {structure}", wire.value);
            let enters = |found: &String| found.strip_prefix(&entry).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'));
            if wire.entries.iter().flatten().any(enters) {
                return None;
            }
        }
        if branch.vertical {
            let (x, y) = *via.first()?;
            let across = if hundredths(self.at).0 >= branch.at.0 { ACROSS } else { -ACROSS };
            via.push((x + crate::rerouting::unit(across), y));
        }
        Some((into, via))
    }

    /// The junction of a branch whose frame is `body`, in units of that frame: its first point (notation 2.4). One off the
    /// grid of units is left to the drawing, as for a branch by a drag.
    fn junction_in(&self, body: usize) -> Option<(i64, i64)> {
        let branch = self.branch.filter(|branch| branch.body == body)?;
        let (x, y) = (branch.at.0 - branch.origin.0, branch.at.1 - branch.origin.1);
        (x % 100 == 0 && y % 100 == 0).then(|| (crate::rerouting::unit(x), crate::rerouting::unit(y)))
    }

    /// The terminal under the pointer that is an end of this wire, within `reach` units, shown.
    pub fn find_over(&mut self, drawing: &Drawing, reach: f32, visible: &dyn Fn(Option<usize>) -> bool) {
        let at = self.at;
        // The terminal that faces its start is no end of it: the wire would have no length.
        let start = facing(drawing, self.from).filter(|_| self.taken == Taken::Nothing);
        self.over = drawing
            .ports
            .iter()
            .enumerate()
            .filter(|(index, port)| visible(port.within) && Some(*index) != start)
            .filter(|(index, port)| self.verdicts.get(*index).is_some_and(Option::is_some) && self.away(drawing, (*index, port)) <= reach)
            .min_by(|a, b| self.away(drawing, *a).total_cmp(&self.away(drawing, *b)).then_with(|| nearer(a.1, b.1, at)))
            .map(|(index, _)| index);
        self.notch = None;
        // No terminal there: a notch on the edge of a structure stands for the value that enters by it.
        if self.over.is_none()
            && let Some((value, notch)) = notch_near(drawing, at, reach, visible)
            && self.verdicts.get(value).is_some_and(Option::is_some)
        {
            (self.over, self.notch) = (Some(value), Some(centre(notch)));
        }
    }

    /// How far the pointer is from the end `index` of the wire, as [`distance`]; none on the pill of a hole that it fills.
    fn away(&self, drawing: &Drawing, (index, port): (usize, &Port)) -> f32 {
        match self.pill_of(drawing, index) {
            Some(pill) => pill.distance_to_pos(self.at),
            None => distance(port, self.at),
        }
    }

    /// The pill of the hole `index`, in units, when the wire fills it.
    fn pill_of(&self, drawing: &Drawing, index: usize) -> Option<egui::Rect> {
        crate::select::node_rect(drawing, self.holes.get(&index)?.input.placed?)
    }

    /// Where the wire reaches the terminal `index`, in units: its centre; for a hole that it fills, whose terminal is on the other side, the middle
    /// of the left side of its pill.
    pub fn reaches(&self, drawing: &Drawing, index: usize) -> Option<Pos2> {
        let port = centre(drawing.ports.get(index)?);
        Some(self.pill_of(drawing, index).map_or(port, |pill| Pos2::new(pill.left(), port.y)))
    }

    /// Where the wire ends as it shows: at the terminal or the notch it snaps to, else at the pointer.
    fn end(&self, drawing: &Drawing) -> Pos2 {
        self.notch.or_else(|| self.over.and_then(|over| self.reaches(drawing, over))).unwrap_or(self.at)
    }

    /// What a drop on `port` would do.
    pub fn drop_on(&self, drawing: &Drawing, port: usize, rules: Rules) -> Option<Drop> {
        let verdict = self.verdicts.get(port)?.as_ref()?;
        let target = self.end_of(drawing, port)?;
        // The input that the wire reaches, whichever end the gesture holds; for Ctrl and a drag on an output, its readers,
        // which it replaces.
        let input = if target.input { target } else { drawing.ports.get(self.from)? };
        let source = if target.input { drawing.ports.get(self.from)? } else { target };
        let holds = matches!(input.holds, Holds::Wire | Holds::Constant(_)) && !input.order;
        let refused_without_alt = |replace: bool| replace && rules.replace_with_alt && !rules.alt && !matches!(self.taken, Taken::Readers(_));
        // A new wire of a struct where a field of it fits offers its fields (notation 2.7).
        let offers = match verdict {
            Verdict::Refused { wrong_type: true, .. } if self.taken == Taken::Nothing && self.field.is_none() => {
                self.field_fits.get(port).cloned().flatten()
            }
            _ => None,
        };
        Some(match (verdict, offers) {
            (Verdict::Refused { .. }, Some(_)) if refused_without_alt(holds) => Drop::Refused(occupied(input)),
            (Verdict::Refused { .. }, Some(offers)) => Drop::Field { replace: holds, offers },
            (verdict, _) => self.drop_of(drawing, (port, verdict), (source, input), holds, rules)?,
        })
    }

    /// The terminal `port` as an end of the wire: for a hole that the wire fills, the input that the hole stands for.
    fn end_of<'a>(&'a self, drawing: &'a Drawing, port: usize) -> Option<&'a Port> {
        self.holes.get(&port).map(|hole| &hole.input).or_else(|| drawing.ports.get(port))
    }

    /// What a drop does on the terminal `port`, of this verdict, that offers no field: `source` and `input`, the ends of the wire.
    fn drop_of(
        &self,
        drawing: &Drawing,
        (port, verdict): (usize, &Verdict),
        (source, input): (&Port, &Port),
        holds: bool,
        rules: Rules,
    ) -> Option<Drop> {
        let refused_without_alt = |replace: bool| replace && rules.replace_with_alt && !rules.alt && !matches!(self.taken, Taken::Readers(_));
        // A field is judged by its own type (commands.md 9.11).
        let carried = self.field.as_ref().map_or((source.ty, source.family.as_str()), |field| (field.ty, field.family.as_str()));
        Some(match verdict {
            Verdict::Takes { replaces, .. } if refused_without_alt(*replaces) => Drop::Refused(occupied(input)),
            Verdict::Takes { replaces, exits } if exits.is_empty() => Drop::Wire { replace: *replaces, accept_mismatch: false, through: Vec::new() },
            // Ctrl and a drag moves the end of a wire: a new one takes a value out of a loop.
            Verdict::Takes { .. } if self.taken != Taken::Nothing => Drop::Refused(match out_by_ctrl() {
                Verdict::Refused { refusal, .. } => refusal,
                Verdict::Takes { .. } => return None,
            }),
            // Out of loops, the type is that of the passages chosen: a value in an array per `collect` (spec 6.2).
            Verdict::Takes { replaces, exits } => {
                let through = passages(drawing, source, input, exits, rules.alt);
                let collects = through.iter().filter(|passage| **passage == "collect").count();
                let refusal = match self.holes.get(&port) {
                    Some(hole) => hole.refusal_of(drawing, carried, collects),
                    None => refusal_of(drawing, carried, input, collects),
                };
                match refusal {
                    None => Drop::Wire { replace: *replaces, accept_mismatch: false, through },
                    Some(_) if rules.accept_mismatch => Drop::Wire { replace: *replaces, accept_mismatch: true, through },
                    Some(refusal) => Drop::Refused(refusal),
                }
            }
            Verdict::Refused { wrong_type: true, .. } if rules.accept_mismatch => {
                if refused_without_alt(holds) {
                    Drop::Refused(occupied(input))
                } else {
                    Drop::Wire { replace: holds, accept_mismatch: true, through: Vec::new() }
                }
            }
            Verdict::Refused { refusal, .. } => Drop::Refused(refusal.clone()),
        })
    }

    /// The terminals that would take it now, in the order of the text: Tab goes through them.
    pub fn takers(&self, drawing: &Drawing, rules: Rules, visible: &dyn Fn(Option<usize>) -> bool) -> Vec<usize> {
        (0..drawing.ports.len())
            .filter(|&at| drawing.ports.get(at).is_some_and(|port| visible(port.within)))
            .filter(|&at| matches!(self.drop_on(drawing, at, rules), Some(Drop::Wire { .. } | Drop::Field { .. })))
            .collect()
    }

    /// The source and the end of the wire as it is drawn now, in units: from the start to the pointer, or to the
    /// terminal it snaps to.
    pub fn ends(&self, drawing: &Drawing) -> Vec<(Pos2, Pos2)> {
        let Some(start) = drawing.ports.get(self.from) else { return Vec::new() };
        let end = self.end(drawing);
        if let Some(branch) = self.branch {
            return vec![(unit(branch.at), end)];
        }
        match &self.taken {
            // Every reader, from the output under the pointer.
            Taken::Readers(readers) => readers.iter().filter_map(|&reader| drawing.ports.get(reader)).map(|reader| (end, centre(reader))).collect(),
            Taken::Constant { start, .. } => vec![(unit(*start), end)],
            _ if start.input => vec![(end, centre(start))],
            _ => vec![(self.start.unwrap_or(centre(start)), end)],
        }
    }

    /// The intent of a drop on `port`: the names of the command.
    pub fn intent(&self, drawing: &Drawing, port: usize, replace: bool, accept_mismatch: bool, through: Vec<&'static str>) -> Option<crate::Intent> {
        let start = drawing.ports.get(self.from)?;
        let end = self.end_of(drawing, port)?;
        let (source, target) = if start.input { (end, start) } else { (start, end) };
        Some(match &self.taken {
            Taken::Nothing => {
                // A branch names its wire by its value and the input it reaches, as `wire.route` names it; bends clicked
                // give the routes of the frames they lie in, a value out of a loop none (notation 2.7).
                let routes = if !self.bends.is_empty() || self.holes.contains_key(&port) {
                    self.routes(drawing, port, &through).0
                } else {
                    self.branch_route(drawing, target).map(|(name, _, points)| (name, points)).into_iter().collect()
                };
                let from = match &self.field {
                    Some(field) => format!("{}.{}", start_name(drawing, source), field.path),
                    None => start_name(drawing, source),
                };
                crate::Intent::Wire {
                    from,
                    to: target.name.clone(),
                    arm: (!target.arm.is_empty()).then(|| target.arm.clone()),
                    replace,
                    accept_mismatch,
                    routes,
                    branch: self.branch.is_some(),
                    through,
                    open: self.open.as_ref().map(|open| open.end.clone()),
                }
            }
            Taken::Input(input) => {
                let old = drawing.ports.get(*input)?;
                if *input == port {
                    return None;
                }
                let arm = |port: &Port| (!port.arm.is_empty()).then(|| port.arm.clone());
                crate::Intent::Rewire {
                    disconnect: vec![(format!("{} -> {}", old.value, drawn_end(drawing, old)), arm(old))],
                    connect: vec![(source.name.clone(), target.name.clone(), replace, accept_mismatch, arm(target))],
                }
            }
            Taken::Readers(readers) => crate::Intent::Rewire {
                disconnect: Vec::new(),
                connect: readers
                    .iter()
                    .filter_map(|&reader| drawing.ports.get(reader))
                    .map(|reader| {
                        (end.name.clone(), reader.name.clone(), true, accept_mismatch, (!reader.arm.is_empty()).then(|| reader.arm.clone()))
                    })
                    .collect(),
            },
            Taken::Constant { corner, .. } => return named_constant(drawing, start, end, *corner, replace, accept_mismatch),
        })
    }
}

/// The named constant that a pill dropped on `second` makes (notation 2.6): the constant of `first`, named after that
/// input (N-14, numbered when taken), where its pill was, on the grid of the frame of its node.
fn named_constant(drawing: &Drawing, first: &Port, second: &Port, corner: (i64, i64), replace: bool, accept_mismatch: bool) -> Option<crate::Intent> {
    if first.literal.is_empty() || first.name == second.name {
        return None;
    }
    let within = crate::frames::in_frame_of(drawing, first.body)?;
    let name = crate::signature::fresh(crate::signature::constant_base(&first.caption), &crate::signature::names_taken(drawing));
    let origin = drawing.bodies.get(first.body).map_or((0, 0), |body| body.origin);
    // On the grid of 8 of its frame, in units from its origin.
    let on_grid = |value: i64, origin: i64| crate::rerouting::unit(crate::rerouting::snap(value, origin) - origin);
    let at = (on_grid(corner.0, origin.0), on_grid(corner.1, origin.1));
    let arm = |port: &Port| (!port.arm.is_empty()).then(|| port.arm.clone());
    Some(crate::Intent::NamedConstant {
        value: first.literal.clone(),
        name,
        at: Some(at),
        within,
        first: (first.name.clone(), arm(first)),
        second: Some((second.name.clone(), arm(second))),
        size: None,
        replace,
        accept_mismatch,
    })
}

/// Ctrl and a drag out of a loop: refused, a new wire takes the value out (notation 2.6).
fn out_by_ctrl() -> Verdict {
    let message = en!("Ctrl and a drag does not take a value out of a loop: draw a new wire from it").to_owned();
    Verdict::Refused { refusal: Refusal { code: "wire.out_of_scope", message }, wrong_type: false }
}

/// How a wire names where it starts: the name of its value, or `node.output` when that name is also a value of another
/// body (9.2), which the command would find ambiguous out of its structure.
/// The terminal where the wire of `group` starts, by its index in [`Drawing::ports`].
pub(crate) fn source_of_group(drawing: &Drawing, group: usize) -> Option<usize> {
    drawing.ports.iter().position(|port| !port.input && port.group == Some(group) && !port.name.is_empty())
}

/// The terminal that gives the value of the wire of `group`, when that value enters a structure by a notch, where the wire
/// starts: none for a wire that starts at a terminal of its own.
pub(crate) fn entering(drawing: &Drawing, group: usize) -> Option<usize> {
    let wire = drawing.groups.get(group)?.wire.as_ref().filter(|wire| !wire.starts)?;
    giver(drawing, wire.body, &wire.value, Lines::Whole)
}

/// The fields of the struct that a wire from `start` carries, offered to each terminal that refuses it for its type and
/// where one of them fits (notation 2.7, "A field of a struct"), by its index in [`Drawing::ports`]. Worked out once per
/// kind of end: the type of the value, and what the input takes.
fn offered_fields(drawing: &Drawing, start: &Port, verdicts: &[Option<Verdict>], holes: &HashMap<usize, Filled>) -> Vec<Option<Fits>> {
    type Kind = (Option<usize>, Option<usize>, String, bool, Option<&'static str>);
    let mut known: HashMap<Kind, Option<Fits>> = HashMap::new();
    verdicts
        .iter()
        .zip(&drawing.ports)
        .enumerate()
        .map(|(index, (verdict, port))| {
            if !matches!(verdict, Some(Verdict::Refused { wrong_type: true, .. })) {
                return None;
            }
            let port = holes.get(&index).map_or(port, |hole| &hole.input);
            let (source, target) = if start.input { (port, start) } else { (start, port) };
            if source.ty.is_none() || !labcraft_diagram::takes_field(target) {
                return None;
            }
            let kind = (source.ty, target.ty, target.family.clone(), target.meets, target.bound.map(|bound| bound.as_str()));
            known
                .entry(kind)
                .or_insert_with(|| {
                    let offers = fields_for(drawing, source, target);
                    offers.iter().any(FieldFit::fits).then(|| offers.into())
                })
                .clone()
        })
        .collect()
}

pub(crate) fn start_name(drawing: &Drawing, source: &Port) -> String {
    let elsewhere = drawing.ports.iter().any(|port| !port.input && !port.notch && port.name == source.name && port.body != source.body);
    let node = source.placed.and_then(|placed| drawing.placed.get(placed)).filter(|node| !node.name.is_empty() && node.body == source.body);
    match node {
        Some(node) if elsewhere && !source.input && !source.frame && !source.caption.is_empty() && source.caption != "_" => {
            format!("{}.{}", node.name, source.caption)
        }
        _ => source.name.clone(),
    }
}

/// How each loop that a wire from `source` to `input` leaves takes the value out (notation 2.5, "Out of a loop";
/// decisions of the owner, 2026-11-18): the type of the input chooses, a `last` for the value's type, a `collect` for
/// that type in one array per loop; otherwise each loop its default, a `collect` for a `for` and a `last` for a `loop`.
/// Alt takes the other one. An `error` that a loop gives as a value of its type is a carry instead, from `none`, so that
/// a `loop` stops on it (spec 6.3, Q-7), and Alt takes a `last`; a `for parallel` has no carry (spec 6.2).
pub(crate) fn passages(drawing: &Drawing, source: &Port, input: &Port, exits: &[usize], alt: bool) -> Vec<&'static str> {
    if exits.is_empty() {
        return Vec::new();
    }
    // One type, however the two spell its units (spec 3.3).
    let named = |port: &Port| labcraft_types::with_named_units(type_text(drawing, port));
    let (found, wanted) = (named(source), named(input));
    let count = exits.len();
    let chosen: Vec<&'static str> = if !found.is_empty() && wanted == found {
        vec!["last"; count]
    } else if !found.is_empty() && wanted == format!("{}{found}{}", "[".repeat(count), "]".repeat(count)) {
        vec!["collect"; count]
    } else {
        exits.iter().map(|at| by_default(drawing, *at)).collect()
    };
    taken_out(drawing, &found, chosen, exits, alt)
}

/// How the loop `body` takes a value out when its type chooses nothing: a `for` by a `collect`, a `loop` by a `last`.
fn by_default(drawing: &Drawing, body: usize) -> &'static str {
    if drawing.bodies.get(body).is_some_and(|found| found.each) { "collect" } else { "last" }
}

/// How the loop `body` takes out the value that `input` asks of it from outside, as [`passages`] chooses for a value that is there: by the type of
/// the input.
pub(crate) fn passage_asked(drawing: &Drawing, input: &Port, body: usize, alt: bool) -> &'static str {
    let chosen = match wants(drawing, input) {
        Wants::Array => "collect",
        Wants::Single => "last",
        Wants::Anything => by_default(drawing, body),
    };
    taken_out(drawing, type_asked(drawing, input), vec![chosen], &[body], alt).pop().unwrap_or(chosen)
}

/// How each of the loops `exits` takes out a value that leaves them when nodes move (notation 2.4): what reads the value took its type, that of the
/// port `typed`, before the move, so a `last` keeps this type, known or not, or a carry for an `error`. Alt takes the other one.
pub(crate) fn passages_kept(drawing: &Drawing, typed: &Port, exits: &[usize], alt: bool) -> Vec<&'static str> {
    taken_out(drawing, type_text(drawing, typed), vec!["last"; exits.len()], exits, alt)
}

/// The type of a port as the drawing writes it, empty when it is not known.
fn type_text<'d>(drawing: &'d Drawing, port: &Port) -> &'d str {
    port.ty.and_then(|ty| drawing.types.get(ty)).map_or("", String::as_str)
}

/// The passages `chosen` for a value of the type `found`, one for each of the loops `exits`: a `last` of an `error` is a carry where the loop has
/// one, and Alt takes the other passage.
fn taken_out(drawing: &Drawing, found: &str, chosen: Vec<&'static str>, exits: &[usize], alt: bool) -> Vec<&'static str> {
    let error = found == "error";
    chosen
        .into_iter()
        .zip(exits)
        .map(|(passage, at)| {
            let carried = error && passage == "last" && !drawing.bodies.get(*at).is_some_and(|found| found.parallel);
            match (alt, passage) {
                (false, _) if carried => "carry",
                (false, _) => passage,
                (true, _) if carried => "last",
                (true, "last") => "collect",
                (true, _) => "last",
            }
        })
        .collect()
}

/// What a wire out of loops shows beside the pointer (notation 2.5): the sign of what each loop makes, as its square shows it
/// (5.1), `⇥` for a `last`, `≡` for a `collect` and `↻` for a carry, from the inside out.
pub(crate) fn passage_marks(through: &[&str]) -> String {
    through
        .iter()
        .map(|passage| match *passage {
            "collect" => tl!("≡ collect"),
            "carry" => tl!("↻ carry"),
            _ => tl!("⇥ last value"),
        })
        .collect::<Vec<_>>()
        .join("  ·  ")
}

/// The signs that [`passage_marks`] writes: the font of the panels lacks one, that of the notation has them all.
pub(crate) const SIGNS: [char; 3] = ['≡', '↻', '⇥'];

/// The centre of a port, in units.
pub(crate) fn centre(port: &Port) -> Pos2 {
    Pos2::new(port.x as f32, port.y as f32) / 100.0
}

/// How far `at` is from the terminal `port`: from its centre, or none on the `?` of a hole, which stands for it, so that a
/// wire starts and ends there (notation 2.6, #741), nor on the square that it is a terminal of ([`Port::square`]), nor on what stands
/// outside of the function for an input of it, so that a wire ends there.
pub(crate) fn distance(port: &Port, at: Pos2) -> f32 {
    let hole = port.constant.filter(|_| port.input && matches!(port.holds, Holds::Hole | Holds::Missing));
    let on_it = hole.into_iter().chain(port.square).any(|area| crate::fields::units(area).contains(at));
    if on_it || crate::signature::is_outside(port, at) { 0.0 } else { centre(port).distance(at) }
}

/// The square under `at`, in units (notation 5), by one of its terminals, which stands for it: on the edge of a structure, that of
/// the part of a loop, the one outside on another structure, whatever arm shows; on the edge of the function, its one terminal. A press
/// there takes the square, not one of its terminals (notation 2.6); a wire under way ends there on the terminal ([`distance`]). None on
/// the `?` of a range written whole, `0..?`: that bound has no terminal outside of the square, whose part past the edge stands for it.
/// Of two that the file puts near each other, the one whose middle is the nearer.
pub(crate) fn square_at(drawing: &Drawing, at: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<usize> {
    let under = |port: &Port| port.square.is_some_and(|area| crate::fields::units(area).contains(at)) && visible(port.within);
    let ports = || drawing.real_ports().iter().enumerate().filter(|(_, port)| under(port));
    let away = |port: &Port| port.square.map_or(f32::MAX, |area| crate::fields::units(area).center().distance(at));
    let first = |port: &Port| (port.part.is_empty(), port.frame);
    let (square, _) = ports().min_by(|(_, a), (_, b)| away(a).total_cmp(&away(b)).then(first(a).cmp(&first(b))))?;
    let on_a_hole = |port: &Port| {
        let on_the_edge = port.square.is_some_and(|area| crate::fields::units(area).contains(centre(port)));
        on_the_edge && at.x <= centre(port).x && matches!(port.holds, Holds::Hole | Holds::Missing)
    };
    (!ports().any(|(_, port)| on_a_hole(port))).then_some(square)
}

/// Which of two terminals is nearer `at`: by [`distance`], then, on the square that they share, by their centres, the one inside of
/// the structure first on its middle.
pub(crate) fn nearer(a: &Port, b: &Port, at: Pos2) -> std::cmp::Ordering {
    let of = |port: &Port| (distance(port, at), centre(port).distance(at));
    let ((a_near, a_centre), (b_near, b_centre)) = (of(a), of(b));
    a_near.total_cmp(&b_near).then(a_centre.total_cmp(&b_centre)).then(b.frame.cmp(&a.frame))
}

/// The notches of the drawing (notation 5, "Outer values"), each with the value it lets in as its caption.
fn notches(drawing: &Drawing) -> impl Iterator<Item = &Port> {
    drawing.ports.iter().filter(|port| is_notch(drawing, port))
}

/// Whether `port` is a notch on the outer side of a structure, which no command names.
pub(crate) fn is_notch(drawing: &Drawing, port: &Port) -> bool {
    let structure = || port.placed.and_then(|placed| drawing.placed.get(placed)).is_some_and(|node| !node.holds.is_empty());
    port.input && !port.frame && !port.order && port.name.is_empty() && !port.caption.is_empty() && structure()
}

/// Where the notch that stood at `start` in `old` stands in `new`: that of the same value, on the same structure.
pub(crate) fn notch_again(old: &Drawing, new: &Drawing, start: Pos2) -> Option<Pos2> {
    let key = |drawing: &Drawing, port: &Port| port.placed.and_then(|placed| drawing.placed.get(placed)).map(|placed| placed.key.clone());
    let notch = notches(old).find(|port| centre(port) == start)?;
    let node = key(old, notch);
    notches(new).find(|port| port.caption == notch.caption && key(new, port) == node).map(centre)
}

/// The notch within `reach` units of `at` where a value enters a structure (notation 5, "Outer values"): the terminal of
/// that value, and the notch, which has no name and which no command wires.
pub(crate) fn notch_near<'d>(drawing: &'d Drawing, at: Pos2, reach: f32, visible: &dyn Fn(Option<usize>) -> bool) -> Option<(usize, &'d Port)> {
    let notch = notches(drawing).filter(|port| visible(port.within) && distance(port, at) <= reach).min_by(|a, b| nearer(a, b, at))?;
    // The value of that name in the body that binds it, which the notch says.
    Some((bound(drawing, notch.body, &notch.caption)?, notch))
}

/// The terminal that a wire from `port` starts at: for a notch, that of the value that enters there; else itself.
pub(crate) fn start_of(drawing: &Drawing, port: usize, visible: &dyn Fn(Option<usize>) -> bool) -> Option<usize> {
    let found = drawing.ports.get(port)?;
    if !is_notch(drawing, found) {
        return Some(port);
    }
    notch_near(drawing, centre(found), 1.0, visible).map(|(value, _)| value)
}

/// The terminal that gives the value `name` seen from `body`, in the body around it that binds it; of an input and an output
/// of the function, the input (R-2), since the node that gives the output is then named after itself.
fn bound(drawing: &Drawing, body: usize, name: &str) -> Option<usize> {
    let mut body = body;
    for _ in 0..=drawing.bodies.len() {
        let gives = |port: &Port| !port.input && port.body == body && port.name == name;
        if let Some(value) = drawing.ports.iter().position(gives) {
            return Some(value);
        }
        let owner = drawing.bodies.get(body)?.owner?;
        body = drawing.placed.get(owner)?.body;
    }
    None
}

/// The end of a new wire into `input` as a command names it (commands.md 9.2): `node.input`, or an output of the function by its name.
fn wire_end(input: &Port) -> String {
    input.name.strip_prefix("output ").map_or_else(|| input.name.clone(), str::to_owned)
}

/// The end of the wire that `input` has, as the drawing names it: that of a new one, but for a `collect` or a `last` named by its line,
/// whose wire has the output of its loop for its end where that name tells it apart.
pub(crate) fn drawn_end(drawing: &Drawing, input: &Port) -> String {
    let by_line = input.frame && input.name.starts_with('@') && !input.name.contains('.');
    let wire = input.group.and_then(|group| drawing.groups.get(group)?.wire.as_ref());
    let ends_there = |named: &labcraft_types::WireName| named.wire.rsplit_once("->").is_some_and(|(_, to)| to.trim() == input.name);
    match by_line && !wire.is_some_and(|wire| wire.named.iter().any(ends_there)) {
        true => input.caption.clone(),
        false => wire_end(input),
    }
}

/// The output whose value the input reads, whole, the one it sees. None when a line takes a field of it (`k = s.low`): no wire from the output
/// alone gives that.
pub(crate) fn source_of(drawing: &Drawing, input: &Port) -> Option<usize> {
    giver(drawing, input.body, &input.value, Lines::Whole)
}

/// The output that the input reads by the name that it bears: none when a line gives that name, which hides an outer value (R-3).
pub(crate) fn named_source_of(drawing: &Drawing, input: &Port) -> Option<usize> {
    giver(drawing, input.body, &input.value, Lines::Hide)
}

/// What the lines that draw no node do to a name looked for, which they give to a value (`m = x`) or to a field of it (`k = s.low`).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Lines {
    /// They hide it: no terminal bears it.
    Hide,
    /// One that reads a value whole leads to it.
    Whole,
    /// Each leads to the value that it reads, also for a field.
    Fields,
}

/// The terminal that gives the value `name` seen from `body`: in that body, or in one around it (R-3), as `lines` says for a line.
fn giver<'d>(drawing: &'d Drawing, mut body: usize, mut name: &'d str, lines: Lines) -> Option<usize> {
    // Each step goes along a line or out of a body. In a file with an error, lines can read one another in a ring.
    let most = drawing.bodies.iter().map(|found| found.undrawn_names.len() + 1).sum::<usize>();
    for _ in 0..most {
        let here = drawing.bodies.get(body)?;
        let line = here.undrawn_names.get(name);
        // The terminals before the line: a name that is an input and an output of the function reads the input, beside `err = e1` (R-2).
        // A notch of that name in a structure of the body then stands for the line, and gives no value.
        let gives = |port: &Port| !port.input && port.body == body && port.name == name && !port.name.is_empty() && !(port.notch && line.is_some());
        if let Some(found) = drawing.ports.iter().position(gives) {
            return Some(found);
        }
        match line {
            Some((read, _)) if read.is_empty() || lines == Lines::Hide || (lines == Lines::Whole && read.contains('.')) => return None,
            Some((read, _)) => name = value_of(read),
            None => body = drawing.placed.get(here.owner?)?.body,
        }
    }
    None
}

/// The groups of the wires that carry the value of the output `from`: that of the wire that leaves it, then in each structure that the value
/// enters, that of the wire that leaves its notch, whatever name or field of it the notch stands for.
pub(crate) fn groups_of(drawing: &Drawing, from: usize) -> Vec<usize> {
    let Some(own) = drawing.ports.get(from).and_then(|port| port.group) else { return Vec::new() };
    // Each name of a struct is looked for once, however many structures read its fields.
    let mut structs: HashMap<(usize, &str), bool> = HashMap::new();
    let mut inside = std::collections::BTreeSet::new();
    for notch in drawing.ports.iter().filter(|port| port.notch) {
        let of_the_value = match notch.caption.split_once('.') {
            // The notch of a field has no group: the wire outside is that of the whole struct.
            Some((name, _)) => *structs.entry((notch.body, name)).or_insert_with(|| giver(drawing, notch.body, name, Lines::Fields) == Some(from)),
            None => notch.group == Some(own),
        };
        if of_the_value {
            inside.extend(notch.leads);
        }
    }
    std::iter::once(own).chain(inside).collect()
}

/// The inputs whose wire carries the value of the output `from`, each that sees it (R-3), whatever name it reads it by, by their index in
/// [`Drawing::ports`].
pub(crate) fn readers_of(drawing: &Drawing, from: usize) -> impl Iterator<Item = usize> {
    let value = drawing.ports.get(from).map(|port| port.value.as_str()).unwrap_or_default();
    let groups: HashSet<usize> = groups_of(drawing, from).into_iter().collect();
    drawing
        .ports
        .iter()
        .enumerate()
        .filter(|(_, reader)| reader.input && reader.holds == Holds::Wire)
        .filter(move |(_, reader)| reader.value == value || reader.group.is_some_and(|group| groups.contains(&group)))
        .filter(move |(_, reader)| source_of(drawing, reader) == Some(from))
        .map(|(at, _)| at)
}

/// An old wire that a new one replaces, retracting toward its source (notation 2.4): its route, in units, its colour
/// and its width; whether the new drawing came, and when the first frame of it started the retract.
pub(crate) struct Retract {
    pub points: Vec<Pos2>,
    pub token: &'static str,
    pub width: f32,
    pub drawn: bool,
    pub since: Option<f64>,
}

impl Retract {
    /// The old wire into `input`: the route of its reader that ends nearest the input.
    pub fn of(drawing: &Drawing, input: usize) -> Option<Retract> {
        let port = drawing.ports.get(input)?;
        let group = drawing.groups.get(port.group?)?;
        let wire = group.wire.as_ref()?;
        let at = centre(port);
        let (_, points) = wire.readers.iter().min_by(|a, b| {
            let end = |reader: &(Option<String>, Vec<(i64, i64)>)| reader.1.last().map_or(f32::MAX, |&point| unit(point).distance(at));
            end(a).total_cmp(&end(b))
        })?;
        let points = points.iter().map(|&(x, y)| Pos2::new(x as f32, y as f32) / 100.0).collect();
        Some(Retract { points, token: port.style.token, width: port.style.width as f32 / 100.0, drawn: false, since: None })
    }

    /// The part of its route still drawn at `t` from 0 to 1: from its start, shorter as `t` grows.
    pub fn part(&self, t: f32) -> Vec<Pos2> {
        let lengths: Vec<f32> = self.points.windows(2).map(|pair| pair.first().zip(pair.get(1)).map_or(0.0, |(a, b)| a.distance(*b))).collect();
        let total: f32 = lengths.iter().sum();
        let mut left = total * (1.0 - t.clamp(0.0, 1.0));
        let mut out = Vec::new();
        for (pair, length) in self.points.windows(2).zip(lengths) {
            let (Some(&a), Some(&b)) = (pair.first(), pair.get(1)) else { continue };
            if out.is_empty() {
                out.push(a);
            }
            if left >= length {
                out.push(b);
                left -= length;
            } else {
                if left > 0.0 {
                    out.push(a + (b - a) * (left / length));
                }
                break;
            }
        }
        out
    }
}

/// A point of a route, in units, from hundredths.
pub(crate) fn unit((x, y): (i64, i64)) -> Pos2 {
    Pos2::new(x as f32, y as f32) / 100.0
}

/// A point in units, in hundredths, rounded: the inverse of [`unit`].
pub(crate) fn hundredths(at: Pos2) -> (i64, i64) {
    (hundredths_of(at.x), hundredths_of(at.y))
}

/// A length in units, in hundredths, rounded.
pub(crate) fn hundredths_of(units: f32) -> i64 {
    (units * 100.0).round() as i64
}

/// From the last of `points` down to the height of `reader`, then across to it: how the drawing ends a wire after its last
/// waypoint (notation 2.2).
fn down_then_across(points: &mut Vec<(i64, i64)>, reader: (i64, i64)) {
    if let Some(&(x, _)) = points.last() {
        points.push((x, reader.1));
    }
    points.push(reader);
}

/// The square route from `from` to `to`, in units, as a wire snapped is drawn (notation 2.5).
pub(crate) fn route(from: Pos2, to: Pos2) -> Vec<Pos2> {
    labcraft_diagram::square(hundredths(from), hundredths(to)).into_iter().map(unit).collect()
}

/// Where the reason of a refusal stands: just past the point of the drop.
pub(crate) fn reason_at(at: Pos2) -> Pos2 {
    at + Vec2::new(12.0, 12.0)
}

#[cfg(test)]
mod tests {
    use super::{Retract, route};
    use egui::Pos2;

    #[test]
    fn a_wire_retracts_toward_its_source() {
        let retract = Retract {
            points: vec![Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0)],
            token: "",
            width: 1.0,
            drawn: false,
            since: None,
        };
        assert_eq!(retract.part(0.0), vec![Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0), Pos2::new(10.0, 10.0)]);
        assert_eq!(retract.part(0.5), vec![Pos2::new(0.0, 0.0), Pos2::new(10.0, 0.0)]);
        assert_eq!(retract.part(0.75), vec![Pos2::new(0.0, 0.0), Pos2::new(5.0, 0.0)]);
    }

    #[test]
    fn a_wire_being_drawn_goes_square_through_the_middle() {
        assert_eq!(
            route(Pos2::new(0.0, 0.0), Pos2::new(100.0, 40.0)),
            vec![Pos2::new(0.0, 0.0), Pos2::new(50.0, 0.0), Pos2::new(50.0, 40.0), Pos2::new(100.0, 40.0)]
        );
    }
}
