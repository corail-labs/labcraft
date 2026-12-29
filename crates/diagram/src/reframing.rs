//! Nodes dragged over another frame (notation 2.4, "Moving nodes into another frame"; commands.md 6.7, `node.reframe`):
//! while the drag lasts, the canvas outlines the frame under the pointer and says why it refuses the nodes, from the
//! drawing alone, as `node.reframe` would; the command judges it again at the drop (architecture 12.6). What crosses an
//! edge is judged as a wire is (`crate::wiring`): each value that the nodes read or make, from where it is made to where
//! it is read once they moved.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use crate::ports::{Refusal, around, chain, is_plain, outward, value_of};
use crate::route::strongly_connected;
use crate::shape::{Drawing, Holds, Port, WaitOutside};

/// What a frame would do with nodes dropped into it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reframing {
    /// It takes them. `leaving`: each value that would leave a loop, which `through` of `node.reframe` takes out.
    Takes { leaving: Vec<Leaving> },
    /// It refuses them, as `node.reframe` would.
    Refused(Refusal),
}

/// A value that the move takes out of loops (commands.md 6.7, `through`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Leaving {
    /// Its name, as `through` names it.
    pub value: String,
    /// The port that has its type, by its index in [`Drawing::ports`]: the value keeps this type, which what reads it takes already (notation 2.4).
    /// The port that gives the value, or the one that reads it when a line takes a field (`m = s.low`).
    pub typed: usize,
    /// The bodies of the loops it leaves, from the inside out.
    pub exits: Vec<usize>,
}

/// What a read takes: a value by the port that gives the value, the node that an order wire waits for, or, for a second name
/// (`n = a`), the body of the line that gives that name, which stays when a node moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Source {
    Port(usize),
    Node(usize),
    Line(usize),
}

/// A read of a value by its name. An array or a range has a read for each value.
#[derive(Clone, Copy)]
pub(crate) struct Read<'d> {
    /// What reads: an input, the `after:` of a node, a part of a frame. None for the line of a second name.
    pub port: Option<usize>,
    /// The body where the name is read, and the name: `a` for the line `k = a`, `s` for `m = s.low`.
    pub body: usize,
    pub name: &'d str,
    /// False for a line that takes a field of the value (`m = s.low`).
    whole: bool,
    /// For an order wire, what it waits for. None for a value, which [`Names::source`] finds.
    waits: Option<Source>,
}

impl Read<'_> {
    /// The node that reads; none for a terminal of a frame and for a line.
    pub(crate) fn node(&self, drawing: &Drawing) -> Option<usize> {
        self.port.and_then(|port| drawing.ports.get(port)).filter(|port| !port.frame).and_then(|port| port.placed)
    }
}

/// A point of the search for a cycle: a node, or the line of a second name, by its body and the name that the line binds there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Point<'d> {
    Node(usize),
    Line((usize, &'d str)),
}

/// The two ends of a read in the body that both see, once the nodes moved.
struct Ends<'d> {
    /// The point that gives the value there; none for a terminal of the frame of that body.
    gives: Option<Point<'d>>,
    /// The node that reads, or the structure that holds the reader; none for a line and for a terminal of that frame.
    takes: Option<usize>,
    way: Rc<Way>,
}

fn refused(code: &'static str, message: String) -> Reframing {
    Reframing::Refused(Refusal { code, message })
}

/// What the frame `body` would do with `nodes`, by their index in [`Drawing::placed`], all of one frame, moved into it.
pub fn reframing(drawing: &Drawing, nodes: &[usize], body: usize) -> Reframing {
    let moved: HashSet<usize> = nodes.iter().copied().collect();
    let Some(from) = nodes.first().and_then(|&node| drawing.placed.get(node)).map(|placed| placed.body) else {
        return refused("params.invalid", "no node to move".to_owned());
    };
    let Some(into) = drawing.bodies.get(body).filter(|_| body != from) else {
        return refused("params.invalid", "the nodes are in that frame already".to_owned());
    };
    // A command names a frame by its structure (commands.md 9.2).
    if into.owner.and_then(|owner| drawing.placed.get(owner)).is_some_and(|structure| structure.name.is_empty()) {
        return refused("params.invalid", "this structure has no name that a command gives it: give it a label first".to_owned());
    }
    // What `node.reframe` does not move (commands.md 6.7, R-6).
    for &node in nodes {
        let Some(placed) = drawing.placed.get(node) else { continue };
        let named = if placed.name.is_empty() { "a node" } else { placed.name.as_str() };
        if !placed.holds.is_empty() {
            return refused(
                "params.invalid",
                format!("`{named}` is a structure: moving a structure into another frame is not done yet; move the nodes it holds"),
            );
        }
        // A `next x = …`: its wire goes to the `next` of the loop, and bears no value of its own (a node that `next x = y`
        // reads gives `y`).
        let carried = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).any(|wire| {
            wire.from_node.as_deref() == Some(placed.key.as_str())
                && wire.to.iter().any(|to| to.starts_with("next."))
                && !drawing.ports.iter().any(|port| port.placed == Some(node) && !port.input && !port.frame && port.name == wire.value)
        });
        if carried {
            return refused("params.invalid", "a `next`, a `collect`, a `last` or an `until` stays in its loop body (R-6)".to_owned());
        }
    }
    let made: Vec<&Port> = drawing
        .ports
        .iter()
        .filter(|port| !port.frame && port.placed.is_some_and(|placed| moved.contains(&placed)) && !port.input && is_plain(&port.name))
        .collect();
    // In the body of the function, a value named as an output gives that output (R-2), also when a line gives it (`n = a`).
    let output = |name: &str| drawing.ports.iter().any(|port| port.frame && port.input && port.placed.is_none() && port.caption == name);
    if let Some(port) = made.iter().find(|port| body == 0 && output(&port.name)) {
        return refused(
            "name.taken",
            format!("`{}` is an output of the function: in its body the node would give it (R-2); rename the value first", port.name),
        );
    }
    // A value of the same name in the new frame.
    let names = Names::of(drawing);
    if let Some(port) = made.iter().find(|port| names.bound(body, &port.name).is_some()) {
        return refused("name.taken", format!("`{}` is a value of that frame already: rename one of them, then move the node", port.name));
    }
    let made: HashSet<&str> = made.iter().map(|port| port.name.as_str()).collect();
    Move { drawing, nodes: moved, from, into: body, names, ways: Ways::of(drawing) }.judge(&made)
}

/// The nodes `nodes` moved from the body `from` into the body `into`. Structures and lines do not move.
struct Move<'d> {
    drawing: &'d Drawing,
    nodes: HashSet<usize>,
    from: usize,
    into: usize,
    names: Names<'d>,
    ways: Ways<'d>,
}

impl<'d> Move<'d> {
    /// The body of a node, once the nodes moved.
    fn body_of(&self, node: usize) -> usize {
        if self.nodes.contains(&node) { self.into } else { self.drawing.placed.get(node).map_or(0, |found| found.body) }
    }

    fn source(&self, read: &Read<'d>) -> Option<Source> {
        read.waits.or_else(|| self.names.source(read.body, read.name))
    }

    /// Where the value `name` of `source` stands, once the nodes moved: its body, and its point there, none for a terminal of the frame.
    fn stands(&self, source: Source, name: &'d str) -> (usize, Option<Point<'d>>) {
        let node = match source {
            Source::Line(body) => return (body, Some(Point::Line((body, name)))),
            Source::Node(node) => node,
            Source::Port(port) => match self.drawing.ports.get(port) {
                Some(Port { frame: false, placed: Some(node), .. }) => *node,
                port => return (port.map_or(0, |port| port.body), None),
            },
        };
        (self.body_of(node), Some(Point::Node(node)))
    }

    fn ends(&self, read: &Read<'d>, source: Source) -> Ends<'d> {
        let ((body, point), node) = (self.stands(source, read.name), read.node(self.drawing));
        let way = self.ways.between(body, node.map_or(read.body, |node| self.body_of(node)));
        Ends { gives: way.out_of.map(Point::Node).or(point), takes: way.into.or(node), way }
    }

    /// Whether the body `inner` is `outer` or stands in it.
    fn sees(&self, inner: usize, outer: usize) -> bool {
        self.ways.between(outer, inner).structures == 0
    }

    /// `made`: the names of the values that the nodes make. The move changes only what the nodes read and what reads one of these names.
    fn judge(&self, made: &HashSet<&str>) -> Reframing {
        let (mut inputs, waits) = (inputs(self.drawing), waits(self.drawing, &self.names));
        // In the structure that would hold the nodes, their value is inside: its notch goes.
        let holding: HashSet<usize> = outward(self.drawing, self.into).collect();
        let notch_goes = |read: &Read<'d>| {
            let structure = read.port.and_then(|port| self.drawing.ports.get(port)).filter(|port| port.unread).and_then(|port| port.placed);
            let holds_them =
                structure.and_then(|at| self.drawing.placed.get(at)).is_some_and(|at| at.holds.iter().any(|body| holding.contains(body)));
            let moves = |source: Source| matches!(self.stands(source, read.name).1, Some(Point::Node(node)) if self.nodes.contains(&node));
            holds_them && made.contains(read.name) && self.source(read).is_some_and(moves)
        };
        inputs.retain(|read| !notch_goes(read));
        // Each value that leaves loops, by its name, with the read that takes the value out of the most of them, and those loops.
        let mut left: BTreeMap<&str, (Read<'d>, Vec<usize>)> = BTreeMap::new();
        // Each value that leaves structures, by its name, with how many it leaves at most.
        let mut given: HashMap<&str, usize> = HashMap::new();
        // What `node.reframe` refuses in the order of the reads: a structure that reads what it gives, or a name that would be hidden, with
        // whether it is the name of a node moved.
        let mut faults: Vec<Option<(&str, bool)>> = Vec::new();
        // In the bodies that see both ends of a read, the nodes moved, and the structures that hold them.
        let mut changed: HashSet<usize> = HashSet::new();
        let mut order_crosses = false;
        let around_the_old_frame = around(self.drawing, self.from);
        // The order wires come last: `given` is then complete.
        for read in inputs.iter().copied().chain(lines(self.drawing)).chain(waits.iter().copied()) {
            let reader_moves = read.node(self.drawing).is_some_and(|node| self.nodes.contains(&node));
            // A label (`after: #mul`) names the node that it waits for, and is the name of no value.
            let waits_for_a_node_moved = matches!(read.waits, Some(Source::Node(node)) if self.nodes.contains(&node));
            if !reader_moves && !waits_for_a_node_moved && !made.contains(read.name) {
                continue;
            }
            let Some(source) = self.source(&read) else { continue };
            let (home, point) = self.stands(source, read.name);
            let source_moves = matches!(point, Some(Point::Node(node)) if self.nodes.contains(&node));
            let Ends { gives, takes, way } = self.ends(&read, source);
            let (order, leaves) = (read.waits.is_some(), way.structures > 0);
            // Whether another value of that name stands between the source and the reader (R-3).
            let hidden = match (source_moves, reader_moves) {
                (true, true) => false,
                // The value of a node moved.
                (false, false) => home != self.into && self.sees(read.body, self.into) && self.sees(self.into, home),
                _ if leaves || order => false,
                (false, true) => self.names.source(self.into, read.name) != Some(source),
                (true, false) => {
                    let outer = around_the_old_frame.and_then(|body| self.names.source(body, read.name));
                    let outer = outer.map(|outer| self.stands(outer, read.name).0);
                    outer.is_some_and(|outer| outer != self.into && self.sees(outer, self.into))
                }
            };
            if hidden && reader_moves {
                return refused("wire.out_of_scope", format!("`{}` cannot be seen from there: a value of the same name hides it (R-3)", read.name));
            }
            if hidden {
                faults.push(Some((read.name, source_moves)));
            }
            if source_moves == reader_moves {
                continue;
            }
            if leaves && order {
                // An order wire does not leave a structure (R-17): the node waited for is in a body around the waiter.
                order_crosses = true;
            } else if leaves {
                if gives == takes.map(Point::Node) {
                    faults.push(None);
                }
                if left.get(read.name).map_or(0, |(_, known)| known.len()) < way.exits.len() {
                    left.insert(read.name, (read, way.exits.clone()));
                }
                let known = given.entry(read.name).or_default();
                *known = way.structures.max(*known);
            }
            if let Some(Point::Node(node)) = if reader_moves { gives.and(takes).map(Point::Node) } else { gives } {
                changed.insert(node);
            }
        }
        for fault in faults {
            match fault {
                None => return refused("wire.cycle", CYCLE.to_owned()),
                // The structures that a value leaves give the value under names that nothing else has (N-14), so it hides nothing, nor is it hidden.
                Some((name, _)) if given.contains_key(name) => {}
                Some((name, true)) => {
                    return refused("wire.out_of_scope", format!("`{name}` would no longer be seen where it is read: another value hides it (R-3)"));
                }
                Some((name, false)) => {
                    let message = format!("in that frame, the node moved would hide `{name}` from what reads it: rename one of them first");
                    return refused("wire.out_of_scope", message);
                }
            }
        }
        if self.closes_a_cycle(inputs.into_iter().chain(waits), &given, &changed) {
            return refused("wire.cycle", CYCLE.to_owned());
        }
        if order_crosses {
            return refused("wire.out_of_scope", "an order wire (`after:`) would cross the edge of a structure, which it does not (R-17)".to_owned());
        }
        Reframing::Takes { leaving: self.leaving(left) }
    }

    /// Whether one of the nodes `changed` depends on itself. `reads`: those of the ports. One search goes back from all of these nodes, so that a
    /// line that none of them depends on costs nothing, and a line that many of them depend on is visited once.
    fn closes_a_cycle(&self, reads: impl Iterator<Item = Read<'d>>, given: &HashMap<&str, usize>, changed: &HashSet<usize>) -> bool {
        if changed.is_empty() {
            return false;
        }
        // The reads by the body and the node where each stands once the nodes moved, and the bodies by the one around each.
        let place = |read: Read<'d>| {
            let node = read.node(self.drawing);
            ((node.map_or(read.body, |node| self.body_of(node)), node), read)
        };
        let mut placed: Vec<((usize, Option<usize>), Read<'d>)> = reads.map(place).collect();
        placed.sort_by_key(|(place, _)| *place);
        let mut inside: Vec<(usize, usize)> = (0..self.drawing.bodies.len()).filter_map(|body| Some((around(self.drawing, body)?, body))).collect();
        inside.sort_unstable();
        // What a point reads in its body: a structure, what its bodies read from outside it.
        let sources = |point: Point<'d>| -> Vec<Point<'d>> {
            let (node, mut reads, mut bodies): (_, Vec<Read<'d>>, _) = match point {
                Point::Line((body, name)) => (None, line(self.drawing, body, name).into_iter().collect(), Vec::new()),
                Point::Node(node) => {
                    let own = run(&placed, |(place, _)| *place, (self.body_of(node), Some(node)));
                    let holds = self.drawing.placed.get(node).map(|found| found.holds.clone()).unwrap_or_default();
                    (Some(node), own.iter().map(|(_, read)| *read).collect(), holds)
                }
            };
            while let Some(body) = bodies.pop() {
                reads.extend(run(&placed, |((of, _), _)| *of, body).iter().map(|(_, read)| *read));
                reads.extend(lines_of(self.drawing, body));
                bodies.extend(run(&inside, |(outer, _)| *outer, body).iter().map(|(_, inner)| *inner));
            }
            let source = |read: &Read<'d>| {
                let ends = self.ends(read, self.source(read)?);
                // Past the edges of structures, an `after:` finds a value only if another reader takes the value at least as far out. Otherwise
                // the name is unknown there, and only the order wire is refused. So is one between two bodies of one structure.
                let known = given.get(read.name).copied().unwrap_or_default();
                let within = ends.gives == node.map(Point::Node);
                let counts = read.waits.is_none() || ends.way.structures == 0 || (ends.way.structures <= known && !within);
                ends.gives.filter(|_| counts && ends.takes == node)
            };
            reads.iter().filter_map(source).collect()
        };
        // The points that the nodes depend on, the nodes first, each with a number, and the numbers of what each point reads.
        let mut points: Vec<Point<'d>> = changed.iter().map(|&node| Point::Node(node)).collect();
        let mut numbers: HashMap<Point<'d>, usize> = points.iter().enumerate().map(|(number, &point)| (point, number)).collect();
        let mut edges: Vec<Vec<usize>> = Vec::new();
        while let Some(&point) = points.get(edges.len()) {
            #[cfg(test)]
            crate::ports::POINTS_VISITED.with(|count| count.set(count.get() + 1));
            let number = |source: Point<'d>| {
                *numbers.entry(source).or_insert_with(|| {
                    points.push(source);
                    points.len() - 1
                })
            };
            edges.push(sources(point).into_iter().map(number).collect());
        }
        // A point depends on itself when it reads itself, or when another point that it depends on depends on it.
        strongly_connected(&edges).iter().any(|part| match part.as_slice() {
            [alone] => *alone < changed.len() && edges.get(*alone).is_some_and(|read| read.contains(alone)),
            part => part.iter().any(|&number| number < changed.len()),
        })
    }

    /// The values of `left`, each with the port that has its type ([`Leaving::typed`]).
    fn leaving(&self, left: BTreeMap<&str, (Read<'d>, Vec<usize>)>) -> Vec<Leaving> {
        let has_type = |port: &usize| self.drawing.ports.get(*port).is_some_and(|port| port.ty.is_some());
        let mut known = HashMap::new();
        let of_value = |(value, (read, exits)): (&str, (Read<'d>, Vec<usize>))| {
            let source = self.source(&read)?;
            let (giver, whole) = self.giver(source, read.name, &mut known)?;
            // The lines take a field. Its type, which can be `error`, is that of the port that reads the field, not that of the giver.
            let typed = read.port.filter(|reader| !whole && has_type(reader)).unwrap_or(giver);
            Some(Leaving { value: value.to_owned(), typed, exits })
        };
        left.into_iter().filter_map(of_value).collect()
    }

    /// The port that gives the value `name` of `source` through the lines of second names, and whether these lines take the value whole. None for
    /// names that read one another in a ring, in a file with an error. `known`: the answer for each line followed before, so that several names
    /// of one chain follow the chain once.
    fn giver(&self, mut source: Source, mut name: &'d str, known: &mut HashMap<(usize, &'d str), Option<(usize, bool)>>) -> Option<(usize, bool)> {
        let mut followed = Vec::new();
        let mut giver = loop {
            let body = match source {
                Source::Port(port) => break Some((port, true)),
                Source::Node(_) => break None,
                Source::Line(body) => body,
            };
            if let Some(&giver) = known.get(&(body, name)) {
                break giver;
            }
            known.insert((body, name), None);
            let Some(read) = line(self.drawing, body, name) else { break None };
            followed.push(((body, name), read.whole));
            let Some(next) = self.names.source(body, read.name) else { break None };
            (source, name) = (next, read.name);
        };
        for (line, takes_it_whole) in followed.into_iter().rev() {
            giver = giver.map(|(port, whole)| (port, whole && takes_it_whole));
            known.insert(line, giver);
        }
        giver
    }
}

/// The items of `sorted` whose key is `wanted`.
fn run<T, K: Ord>(sorted: &[T], key: impl Fn(&T) -> K, wanted: K) -> &[T] {
    let from = sorted.partition_point(|item| key(item) < wanted);
    let to = sorted.partition_point(|item| key(item) <= wanted);
    sorted.get(from..to).unwrap_or_default()
}

/// Why a move that closes a cycle is refused.
const CYCLE: &str = "the move would close a cycle: a structure would read what it gives (spec 6.2)";

/// How a value goes from the body where it is made to the body where it is read. Structures do not move, so a drag changes no way.
#[derive(Default)]
pub(crate) struct Way {
    /// In the body that both see, the structure that holds the maker, and the one that holds the reader; none for an end that stands in that body
    /// itself.
    pub out_of: Option<usize>,
    pub into: Option<usize>,
    /// How many structures the value leaves, and the bodies of the loops among them, from the inside out.
    structures: usize,
    exits: Vec<usize>,
}

/// The ways between bodies, each worked out once, however many values take it.
pub(crate) struct Ways<'d> {
    drawing: &'d Drawing,
    known: RefCell<HashMap<(usize, usize), Rc<Way>>>,
    within_a_body: Rc<Way>,
}

impl<'d> Ways<'d> {
    pub(crate) fn of(drawing: &'d Drawing) -> Ways<'d> {
        Ways { drawing, known: RefCell::default(), within_a_body: Rc::default() }
    }

    /// The way from the body `from` to the body `to`.
    pub(crate) fn between(&self, from: usize, to: usize) -> Rc<Way> {
        if from == to {
            return Rc::clone(&self.within_a_body);
        }
        let drawing = self.drawing;
        let way = || {
            let (from, to) = (chain(drawing, from), chain(drawing, to));
            let shared = from.iter().rev().zip(to.iter().rev()).take_while(|(from, to)| from == to).count();
            let left = from.get(..from.len() - shared).unwrap_or_default();
            let entered = to.get(..to.len() - shared).unwrap_or_default();
            let holder = |bodies: &[usize]| drawing.bodies.get(*bodies.last()?)?.owner;
            let exits = left.iter().copied().filter(|&body| drawing.bodies.get(body).is_some_and(|found| found.looping)).collect();
            Rc::new(Way { out_of: holder(left), into: holder(entered), structures: left.len(), exits })
        };
        Rc::clone(self.known.borrow_mut().entry((from, to)).or_insert_with(way))
    }
}

/// What each name names in each body. A name is looked for when it is asked, and once: a drag asks for few of them.
pub(crate) struct Names<'d> {
    drawing: &'d Drawing,
    /// The ports where a wire starts, by their body and their name, notches left out (they stand for a value of a body around).
    ports: HashMap<(usize, &'d str), usize>,
    known: RefCell<HashMap<(usize, &'d str), Option<Source>>>,
}

impl<'d> Names<'d> {
    pub(crate) fn of(drawing: &'d Drawing) -> Names<'d> {
        let mut ports = HashMap::new();
        for (index, port) in drawing.ports.iter().enumerate().filter(|(_, port)| !port.input && !port.notch && !port.name.is_empty()) {
            ports.entry((port.body, port.name.as_str())).or_insert(index);
        }
        Names { drawing, ports, known: RefCell::default() }
    }

    /// What `body` itself binds to `name`: the port of a value, or the line of a second name (`k = x`). A port comes before a line: a name that is
    /// an input and an output of the function reads the input, beside `err = e1` (R-2).
    fn bound(&self, body: usize, name: &str) -> Option<Source> {
        let line = || self.drawing.bodies.get(body).is_some_and(|found| found.undrawn_names.contains_key(name)).then_some(Source::Line(body));
        self.ports.get(&(body, name)).map(|&port| Source::Port(port)).or_else(line)
    }

    /// What `name` names in `body`: what the nearest body around binds to that name, which hides an outer value of that name (R-3).
    pub(crate) fn source(&self, body: usize, name: &'d str) -> Option<Source> {
        let known = self.known.borrow().get(&(body, name)).copied();
        known.unwrap_or_else(|| {
            let source = outward(self.drawing, body).find_map(|around| self.bound(around, name));
            self.known.borrow_mut().insert((body, name), source);
            source
        })
    }
}

/// The reads of values by the ports: one for each value or second name that an input reads, and one for each notch that `layout` alone makes
/// (spec 11), which brings a value into its structure though nothing reads it there yet. An output of the function that a line gives (`n = a`)
/// has none beside that of the line.
pub(crate) fn inputs(drawing: &Drawing) -> Vec<Read<'_>> {
    let given_by_a_line = |port: &Port| {
        let of_the_function = port.frame && port.placed.is_none();
        of_the_function && drawing.bodies.get(port.body).is_some_and(|body| body.undrawn_names.contains_key(&port.caption))
    };
    let ports = drawing.ports.iter().enumerate().filter(|(_, port)| port.input && !port.order && port.holds == Holds::Wire && !port.value.is_empty());
    let unread = drawing.ports.iter().enumerate().filter(|(_, port)| port.unread && port.input && !port.frame);
    // The name is read in the frame around the structure.
    let around = |port: &Port| port.placed.and_then(|structure| drawing.placed.get(structure)).map_or(port.body, |structure| structure.body);
    let notches = unread.map(move |(at, port)| Read { port: Some(at), body: around(port), name: port.enters_as(), whole: true, waits: None });
    ports
        .filter(|(_, port)| !given_by_a_line(port) && !port.unread)
        .flat_map(|(at, port)| {
            let value = port.in_parts.is_empty().then_some(&port.value);
            let values = value.into_iter().chain(&port.in_parts);
            values.map(move |name| Read { port: Some(at), body: port.body, name, whole: true, waits: None })
        })
        .chain(notches)
        .collect()
}

/// The reads of the lines of second names, body by body.
pub(crate) fn lines(drawing: &Drawing) -> impl Iterator<Item = Read<'_>> {
    (0..drawing.bodies.len()).flat_map(move |body| lines_of(drawing, body))
}

/// The reads of the lines of `body`: one for the lines side by side that read one name, since all of them have one verdict.
fn lines_of(drawing: &Drawing, body: usize) -> impl Iterator<Item = Read<'_>> {
    let mut last = "";
    let shown = drawing.bodies.get(body).into_iter().flat_map(|found| found.undrawn_names.values());
    shown.map(move |(shown, _)| line_read(body, shown)).filter(move |read| std::mem::replace(&mut last, read.name) != read.name)
}

/// The read of the line that binds `name` in `body`.
fn line<'d>(drawing: &'d Drawing, body: usize, name: &str) -> Option<Read<'d>> {
    drawing.bodies.get(body)?.undrawn_names.get(name).map(|(shown, _)| line_read(body, shown))
}

fn line_read(body: usize, shown: &str) -> Read<'_> {
    Read { port: None, body, name: value_of(shown), whole: !shown.contains('.'), waits: None }
}

/// The reads of the order wires, each with the node it waits for, the value when no node makes it, or the line of the second name it waits for.
pub(crate) fn waits<'d>(drawing: &'d Drawing, names: &Names<'d>) -> Vec<Read<'d>> {
    // The `after:` of each node, by its name, at which the entry of an order wire ends: `z.after`, `@6.after` (`command_names`).
    let ports = || drawing.ports.iter().enumerate().filter(|(_, port)| port.order && !port.latent);
    let orders: HashMap<&str, usize> = ports().map(|(index, port)| (port.name.as_str(), index)).collect();
    if orders.is_empty() {
        return Vec::new();
    }
    let keys: HashMap<&str, usize> = drawing.placed.iter().enumerate().map(|(at, placed)| (placed.key.as_str(), at)).collect();
    let mut found = Vec::new();
    for wire in drawing.groups.iter().filter_map(|group| group.wire.as_ref()) {
        for (name, end) in wire.entries.iter().flatten().filter_map(|entry| entry.split_once(" -> ")) {
            let Some(&port) = orders.get(end) else { continue };
            let node = wire.from_node.as_deref().and_then(|key| keys.get(key).copied());
            let source = match (names.source(wire.body, name), node) {
                (Some(Source::Port(_)), Some(node)) => Source::Node(node),
                // A label (`after: #mul`) names the node itself.
                (None, Some(node)) if name.starts_with('#') => Source::Node(node),
                // A value that no node makes, or a second name, whose line stays.
                (Some(source), _) => source,
                // A value whose port bears another name. When its wire leaves a notch, the value is further out, and is not judged here.
                (None, _) if wire.starts => Source::Line(wire.body),
                (None, _) => continue,
            };
            found.push(Read { port: Some(port), body: wire.body, name, whole: true, waits: Some(source) });
        }
    }
    // The labels of the bodies around, which no wire shows.
    if !drawing.waits_outside.is_empty() {
        let of_node: HashMap<usize, (usize, usize)> = ports().filter_map(|(index, port)| Some((port.placed?, (index, port.body)))).collect();
        found.extend(drawing.waits_outside.iter().filter_map(|WaitOutside { waiter, waited, label }| {
            let &(port, body) = of_node.get(waiter)?;
            Some(Read { port: Some(port), body, name: label, whole: true, waits: Some(Source::Node(*waited)) })
        }));
    }
    found
}
