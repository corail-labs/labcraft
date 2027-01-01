//! A hole on a line of its own, `b = ?` (spec 5.1), as the end of a wire: a wire from a value gives it to what reads the hole (commands.md 6.7,
//! `wire.connect`). And the left edge of a structure, where a wire drawn back from an input inside makes one (`wire.enter`).

use std::collections::{HashMap, HashSet};

use crate::ports::{
    Refusal, Values, Verdict, arm_around, heights_on_the_left, judge_hidden, judged, left_edge, named_structures, outward, refusal_of, takes_field,
    value_of,
};
use crate::reframing::{Names, Source, inputs, waits};
use crate::shape::{Drawing, FieldOf, Holds, Placed, Port};

/// What reads a hole.
#[derive(Clone, Copy)]
struct Reader<'d> {
    /// The input, the `after:` or the output of the function, with its index in [`Drawing::ports`]; none for the line of a second name.
    port: Option<(usize, &'d Port)>,
    /// The body that reads the name of the hole, where the wire writes that of its value: through a second name, that of its line.
    body: usize,
    /// Whether it reads the hole by its own name.
    direct: bool,
}

impl Reader<'_> {
    /// Whether the wire can write a field of its value there (commands.md 9.11). The line of a second name takes one (`c = s.volts`), whatever
    /// reads that name.
    fn takes_field(&self) -> bool {
        !self.direct || self.port.is_none_or(|(_, port)| takes_field(port))
    }

    /// Why it cannot read the value of `source` by its name (R-3). A notch that nothing reads brings the value to each body of its structure.
    fn hidden(&self, drawing: &Drawing, values: &Values<'_>, source: &Port) -> Option<Refusal> {
        let unread = self.port.filter(|(_, port)| port.unread).and_then(|(_, port)| port.placed).and_then(|placed| drawing.placed.get(placed));
        let Some(structure) = unread else { return judge_hidden(drawing, values, source, self.body) };
        let each: Option<Vec<Refusal>> = structure.holds.iter().map(|&body| judge_hidden(drawing, values, source, body)).collect();
        each?.pop()
    }
}

/// A name as a body reads it, with that body.
type Named<'n> = (usize, &'n str);

/// What reads each hole of `drawing`, by the port of the hole, through second names (`c = b`) too.
fn readers(drawing: &Drawing) -> HashMap<usize, Vec<Reader<'_>>> {
    let names = Names::of(drawing);
    // What each name gives in each body, with the body that reads the name of the hole: the walk of each one is done once.
    let mut known: HashMap<Named<'_>, Option<(usize, Named<'_>)>> = HashMap::new();
    let mut hole = |body: usize, name| {
        let first = (body, value_of(name));
        let (mut at, mut walked) = (first, Vec::new());
        let found = loop {
            if let Some(found) = known.get(&at) {
                break *found;
            }
            // A ring of names, in a file with an error, gives none.
            known.insert(at, None);
            walked.push(at);
            match names.source(at.0, at.1) {
                Some(Source::Port(port)) => break drawing.ports.get(port).filter(|found| is_hole(found)).map(|_| (port, at)),
                Some(Source::Line(line)) => match drawing.bodies.get(line).and_then(|body| body.undrawn_names.get(at.1)) {
                    Some((shown, _)) => at = (line, value_of(shown)),
                    None => break None,
                },
                Some(Source::Node(_)) | None => break None,
            }
        };
        known.extend(walked.into_iter().map(|at| (at, found)));
        found.map(|(port, last)| (port, last.0, last == first))
    };
    let mut readers: HashMap<usize, Vec<Reader<'_>>> = HashMap::new();
    for read in inputs(drawing).into_iter().chain(waits(drawing, &names)) {
        if let Some(port) = read.port.and_then(|at| Some((at, drawing.ports.get(at)?)))
            && let Some((hole, body, direct)) = hole(read.body, read.name)
        {
            readers.entry(hole).or_default().push(Reader { port: Some(port), body, direct });
        }
    }
    // The lines: one gives an output of the function (`y = b`), another a second name (`c = b`).
    let of_the_function = drawing.ports.iter().enumerate().filter(|(_, port)| port.input && port.frame && port.placed.is_none());
    let outputs: HashMap<&str, (usize, &Port)> = of_the_function.map(|(at, port)| (port.caption.as_str(), (at, port))).collect();
    for (at, found) in drawing.bodies.iter().enumerate() {
        for (name, (shown, _)) in &found.undrawn_names {
            let port = outputs.get(name.as_str()).copied().filter(|_| at == 0);
            if let Some((hole, body, direct)) = hole(at, shown)
                && (direct || port.is_some())
            {
                readers.entry(hole).or_default().push(Reader { port, body, direct });
            }
        }
    }
    readers
}

/// Whether the output `port` is that of a hole on a line of its own, which a wire fills.
pub(crate) fn is_hole(port: &Port) -> bool {
    !port.input && port.holds == Holds::Hole
}

/// What a wire fills by a hole.
#[derive(Clone, Debug)]
pub struct Filled {
    /// The hole as an input: of the type that reads it and says the most, named as a command names the line, in a frame when one of its readers
    /// takes no field.
    pub input: Port,
    /// The terminals that read it whole, by their index in [`Drawing::ports`].
    readers: Vec<usize>,
}

impl Filled {
    /// [`refusal_of`] of the first reader that does not take the value.
    pub fn refusal_of(&self, drawing: &Drawing, carried: (Option<usize>, &str), collects: usize) -> Option<Refusal> {
        self.readers.iter().filter_map(|&reader| drawing.ports.get(reader)).find_map(|reader| refusal_of(drawing, carried, reader, collects))
    }
}

/// What a wire fills by each hole of `drawing`, by the port of the hole.
pub fn filled_as(drawing: &Drawing) -> HashMap<usize, Filled> {
    let mut holes = drawing.ports.iter().enumerate().filter(|(_, port)| is_hole(port)).peekable();
    if holes.peek().is_none() {
        return HashMap::new();
    }
    let readers = readers(drawing);
    holes
        .map(|(at, hole)| {
            let read_by = readers.get(&at).map(Vec::as_slice).unwrap_or_default();
            let whole = || read_by.iter().filter_map(|reader| reader.port).filter(|(_, port)| is_whole(port));
            let typed = whole().map(|(_, port)| port).filter(|port| port.ty.is_some() || !port.family.is_empty());
            // One type says more than what a variable or a family takes.
            let typed = typed.min_by_key(|port| port.ty.is_none() || port.bound.is_some());
            let name = hole.placed.and_then(|node| drawing.placed.get(node)).map_or(&hole.name, |node| &node.name);
            let input = Port {
                input: true,
                frame: read_by.iter().any(|reader| !reader.takes_field()),
                name: name.clone(),
                caption: hole.name.clone(),
                ty: typed.and_then(|port| port.ty),
                family: typed.map(|port| port.family.clone()).unwrap_or_default(),
                meets: typed.is_some_and(|port| port.meets),
                bound: typed.and_then(|port| port.bound),
                ..hole.clone()
            };
            (at, Filled { input, readers: whole().map(|(at, _)| at).collect() })
        })
        .collect()
}

/// Whether `reader` takes the value that it reads as it is: not a field of it, nor an array that holds it.
fn is_whole(reader: &Port) -> bool {
    reader.in_parts.is_empty() && !reader.value.contains('.')
}

/// Gives each hole of `verdicts`, those of the ports of `drawing` for a wire from the output `from`, what it would do with that wire.
pub(crate) fn judge_holes(drawing: &Drawing, from: usize, field: Option<&FieldOf>, verdicts: &mut [Option<Verdict>]) {
    let Some(source) = drawing.ports.get(from).filter(|port| !port.input && !port.name.is_empty()) else { return };
    let holes: Vec<usize> = drawing.ports.iter().enumerate().filter(|(at, port)| *at != from && is_hole(port)).map(|(at, _)| at).collect();
    if holes.is_empty() {
        return;
    }
    // The hole as an input of its line, for the scope and the cycle.
    let ends: Vec<Port> = holes.iter().filter_map(|&at| drawing.ports.get(at)).map(|port| Port { input: true, ..port.clone() }).collect();
    let values = Values::of(drawing);
    let readers = readers(drawing);
    let carried = field.map_or((source.ty, source.family.as_str()), |field| (field.ty, field.family.as_str()));
    let is_field = field.is_some() || (source.notch && source.name.contains('.'));
    for ((&hole, end), verdict) in holes.iter().zip(&ends).zip(judged(drawing, from, field, &ends)) {
        let read_by = readers.get(&hole).map(Vec::as_slice).unwrap_or_default();
        let refused = |refusal, wrong_type| Some(Verdict::Refused { refusal, wrong_type });
        let invalid = |message: String| refused(Refusal { code: "params.invalid", message }, false);
        let judged = match verdict {
            Some(Verdict::Takes { exits, .. }) => {
                let is_unread = |reader: &Reader<'_>| reader.port.is_some_and(|(_, port)| port.unread);
                // Its label alone, in an `after:`, reads no value.
                let read_by_another = |node: &Placed| node.open_wire || (node.times_named > 0 && node.label.is_empty());
                let named = end.placed.and_then(|node| drawing.placed.get(node)).is_some_and(read_by_another);
                let hidden = || read_by.iter().find_map(|reader| reader.hidden(drawing, &values, source));
                // Out of loops, the type is that of the passages, which the editor chooses.
                let wrong = || read_by.iter().filter(|_| exits.is_empty()).find_map(|reader| misfit(drawing, carried, reader.port?.1));
                if read_by.is_empty() && !named {
                    invalid(format!("nothing reads `{}`: a wire gives its value to what reads it (spec 5.1)", end.name))
                } else if is_field && (read_by.iter().all(is_unread) || !read_by.iter().all(Reader::takes_field)) {
                    invalid(format!("a field goes to an input of a node or of a structure: what reads `{}` takes a value itself", end.name))
                } else if let Some(refusal) = hidden() {
                    refused(refusal, false)
                } else if let Some(refusal) = wrong() {
                    refused(refusal, true)
                } else {
                    Some(Verdict::Takes { replaces: false, exits })
                }
            }
            other => other,
        };
        if let Some(found) = verdicts.get_mut(hole) {
            *found = judged;
        }
    }
}

/// Why `reader`, which reads a hole, does not take a value of the type and the family `carried`. Of a reader of one of its fields, or that puts it
/// in an array, the check says it.
fn misfit(drawing: &Drawing, carried: (Option<usize>, &str), reader: &Port) -> Option<Refusal> {
    refusal_of(drawing, carried, reader, 0).filter(|_| is_whole(reader))
}

/// What a structure would do with a wire drawn back from an input inside it and dropped on its left edge: a value to come, a hole outside, enters
/// there and gives that input (notation 2.6, "A value asked from inside").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Inlet {
    /// The structure, by its index in [`Drawing::placed`].
    pub structure: usize,
    /// Its left edge under the header and the tabs, and the heights there of what is on it, as [`crate::Entrance`] gives them.
    pub edge: (i64, i64, i64),
    pub taken: Vec<i64>,
    /// The arm in tabs that holds the structure, by its index in [`Drawing::arms`]: it shows only when that arm does.
    pub within: Option<usize>,
    /// Whether the input holds a wire or a constant, which the wire replaces.
    pub replaces: bool,
    /// Why no wire goes to the input at all.
    pub refusal: Option<Refusal>,
}

/// What each structure around the input `from` would do with a wire drawn back from it. None for an `after:`, which takes no value.
pub fn inlets(drawing: &Drawing, from: usize) -> Vec<Inlet> {
    let Some(input) = drawing.ports.get(from).filter(|port| port.input && !port.order && !port.name.is_empty()) else { return Vec::new() };
    let around: HashSet<usize> = outward(drawing, input.body).filter_map(|body| drawing.bodies.get(body)?.owner).collect();
    if around.is_empty() {
        return Vec::new();
    }
    let refusal = (!input.never.is_empty()).then(|| Refusal { code: "params.invalid", message: input.never.clone() });
    let replaces = matches!(input.holds, Holds::Wire | Holds::Constant(_));
    let heights = heights_on_the_left(drawing);
    named_structures(drawing)
        .filter(|(structure, _)| around.contains(structure))
        .map(|(structure, node)| {
            let edge = left_edge(drawing, node);
            let taken = heights(structure, edge);
            Inlet { structure, edge, taken, within: arm_around(drawing, node), replaces, refusal: refusal.clone() }
        })
        .collect()
}
