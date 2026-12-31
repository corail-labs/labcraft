//! What each name of a function reads where it stands (spec R-2, R-3), and the values that are one wire, since a line `x = y`
//! gives the wire of `y` a second name (spec 5.1, 11). From these, the `wire` entries of `layout` that end at an output, not at a
//! node of its name, and, where several nodes have one name, the node at which each entry ends.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use labcraft_graph::{
    Arg, Function, Id, LayoutItem, LayoutKind, NodeRef, Operand, OrderRef, Rhs, Statement, StatementKind, Target, Terminal, TerminalRef,
};
use labcraft_types::Name;

use crate::constant::{args_among, args_that_fill};
use crate::delete::{inside, sources};
use crate::fragment::{entry_index, index, named_by, read_names};
use crate::model::{Edit, Inputs};
use crate::places::{Slot, args, operand, slots};
use crate::scope::{self, BodyPath, Bound, Loc, Step, Value};
use crate::wire::{Filled, edit_node_text, filled_by, input_name, names_in};
use crate::{Callable, Input, Judge, Kind};

/// The work allowed to [`Namesakes`] for one reading of the entries, by place of the file and at least `MIN_WORK`: nodes inside one another, or
/// many names of one wire, would ask for the square of a file built for it. Two walks of nodes that are not nested take at most half.
const WORK_PER_PLACE: usize = 4;
const MIN_WORK: usize = 1 << 18;

/// The values of a function ([`scope::values`]), each known by its index among them.
pub(crate) struct Bindings {
    pub values: Vec<Value>,
    /// The values of each name, one for each body that binds the name, in the order of the bodies ([`Value::seen_in`]).
    named: HashMap<Name, Vec<usize>>,
}

impl Bindings {
    pub fn of(values: Vec<Value>) -> Bindings {
        let mut named: HashMap<Name, Vec<usize>> = HashMap::new();
        for (id, value) in values.iter().enumerate() {
            named.entry(value.name).or_default().push(id);
        }
        let body = |id: &usize| values.get(*id).map(|value| &value.seen_in);
        for ids in named.values_mut() {
            // The first value of a body stays. Inputs come first: when the same name is an output as well, a read in the body reads the
            // input (R-2).
            ids.sort_by_key(body);
            ids.dedup_by_key(|id| body(id));
        }
        Bindings { values, named }
    }

    /// The value that `name` reads in the body `frame`: that of the innermost body that binds the name (R-3).
    pub fn read(&self, name: Name, frame: &[Step]) -> Option<usize> {
        let ids = self.named.get(&name)?;
        let body = |id: usize| self.values.get(id).map_or(&[][..], |value| value.seen_in.as_slice());
        let mut around = frame;
        loop {
            // Each body that holds `around` and binds the name is the last one up to `around`, or holds that one too.
            let id = *ids.get(ids.partition_point(|id| body(*id) <= around).checked_sub(1)?)?;
            let shared = scope::common_depth(body(id), around);
            if shared == body(id).len() {
                return Some(id);
            }
            around = around.get(..shared)?;
        }
    }

    /// The value that `value` is a second name of, by its line `x = y`.
    pub fn second_name_of(&self, function: &Function, value: &Value) -> Option<usize> {
        let Bound::Line(loc, _) = &value.bound else { return None };
        match &scope::statement(function, loc)?.kind {
            StatementKind::Binding { targets, value: Rhs::Operand(Operand::Path(path)) }
                if matches!(targets.as_ref(), [Target::Name(..)]) && path.rest.is_empty() =>
            {
                self.read(path.first, &loc.body)
            }
            _ => None,
        }
    }

    /// The wire of each value, named by the first of its values: a line `x = y` puts `x` on the wire of `y`, and `k = step.low` gives a
    /// value of its own. Each link is followed once, so a long chain costs its length, and a cycle, in a file under repair, ends.
    pub fn wires(&self, function: &Function) -> HashMap<usize, usize> {
        self.wires_without(function, &|_| false)
    }

    /// [`Bindings::wires`], where a line that `is_gone` takes gives no second name: each of its values has a wire of its own.
    fn wires_without(&self, function: &Function, is_gone: &dyn Fn(&Loc) -> bool) -> HashMap<usize, usize> {
        let mut links: HashMap<usize, Vec<usize>> = HashMap::new();
        for (id, value) in self.values.iter().enumerate() {
            let Bound::Line(loc, _) = &value.bound else { continue };
            if is_gone(loc) {
                continue;
            }
            if let Some(source) = self.second_name_of(function, value) {
                links.entry(id).or_default().push(source);
                links.entry(source).or_default().push(id);
            }
        }
        let mut wires = HashMap::with_capacity(self.values.len());
        for start in 0..self.values.len() {
            let mut pending = vec![start];
            while let Some(id) = pending.pop() {
                if let Entry::Vacant(free) = wires.entry(id) {
                    free.insert(start);
                    pending.extend(links.get(&id).into_iter().flatten());
                }
            }
        }
        wires
    }
}

/// The elements that an argument or the source of an arm can name alone: those of the panel and the element parameters (spec 10.1).
pub(crate) fn elements(edit: &Edit, function: &Function) -> HashSet<Name> {
    let parameters = function.signature.params.iter().filter(|param| param.element).map(|param| param.name);
    edit.file.panel.iter().flat_map(|panel| &panel.items).map(|item| item.name).chain(parameters).collect()
}

/// A name that a statement reads.
pub(crate) struct Read {
    pub name: Name,
    /// The body it is read in.
    pub seen_in: BodyPath,
    /// Whether its wire ends at the structure whose body holds the statement: a `collect`, a `last`, an `until`, `next x = v`, but not an
    /// element of `next x = [v, 1.0]`.
    pub at_holder: bool,
    /// The input that its wire reaches: of the node of the statement, or of the structure whose body holds it.
    input: NodeInput,
}

/// An input of a node, as `check` tells them apart for an entry without a terminal (spec 11).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum NodeInput {
    /// An argument, a field or a clause, whose range has two ends.
    Slot(Slot),
    After,
    /// The source of an arm, by its name.
    Source(Name),
    /// `next x = v`, by its carry: inside, so another input than the initial value.
    Next(Name),
    /// Where a value from outside a structure crosses its edge, whatever reads it inside.
    Edge,
    /// Without a name or a place: the duration of a `timeout`, or the wire of a label where it crosses the edge of a structure.
    Nameless,
    /// Without a name: the selector, which is at place 0, or what the body of this index gives by its `yield`, `collect`, `last` or `until`.
    Unnamed(Option<usize>),
}

impl NodeInput {
    /// The input as an entry that numbers no place counts it: the elements of an array are one (spec 11). An argument keeps its index, which
    /// does not tell the arguments that fill one variadic parameter.
    fn unplaced(self) -> NodeInput {
        match self {
            NodeInput::Slot(Slot::Element(_)) => NodeInput::Slot(Slot::Element(0)),
            input => input,
        }
    }
}

/// What a statement reads: its operands, its `after:` and the sources of its arms (spec 6.5). A unit, an error category and an element of
/// the panel are no values, whatever values have their name (R-1, R-5, R-23).
pub(crate) fn statement_reads(edit: &Edit, judge: &dyn Judge, statement: &Statement, loc: &Loc) -> Vec<Read> {
    statement_reads_of(edit, judge, statement, loc, |_| true)
}

/// The [`statement_reads`] of the names that `wanted` takes: the judge is asked only of a call whose arguments read one.
pub(crate) fn statement_reads_of(edit: &Edit, judge: &dyn Judge, statement: &Statement, loc: &Loc, wanted: impl Fn(Name) -> bool) -> Vec<Read> {
    let mut found = names_read(edit, statement, loc);
    found.retain(|read| wanted(read.name));
    if found.iter().any(|read| matches!(read.input, NodeInput::Slot(Slot::Arg(_)))) {
        let non_values = args_that_fill(edit, judge, statement, Input::takes_no_value);
        found.retain(|read| !matches!(read.input, NodeInput::Slot(Slot::Arg(index)) if non_values.contains(&index)));
    }
    found
}

/// [`statement_reads`], with the units, the categories and the elements among the arguments of a call, which the judge tells apart.
fn names_read(edit: &Edit, statement: &Statement, loc: &Loc) -> Vec<Read> {
    let next = match &statement.kind {
        StatementKind::Binding { targets, value: Rhs::Operand(_) } => match targets.as_ref() {
            [Target::Next(_, carry)] => Some(*carry),
            _ => None,
        },
        _ => None,
    };
    let mut found = Vec::new();
    let mut names = Vec::new();
    // Not `value_slots`: it reads no name in a compound bracket such as `[V/s]`, where `names_in` reads the first.
    for (slot, seen_in) in slots(statement, loc) {
        if let Some(value) = operand(statement, slot) {
            names_in(value, &mut names);
        }
        let at_holder = matches!(slot, Slot::Collect | Slot::Until) || (next.is_some() && slot == Slot::Value);
        let input = match (next, slot) {
            (Some(carry), _) => NodeInput::Next(carry),
            (None, Slot::End(clause)) => NodeInput::Slot(Slot::Source(clause)),
            (None, Slot::Selector) => NodeInput::Unnamed(None),
            (None, Slot::Duration(_)) => NodeInput::Nameless,
            (None, Slot::Yield { arm, .. }) => NodeInput::Unnamed(Some(arm)),
            (None, Slot::Collect | Slot::Until) => NodeInput::Unnamed(loc.body.last().map(|step| step.sub)),
            (None, _) => NodeInput::Slot(slot),
        };
        found.extend(names.drain(..).map(|name| Read { name, seen_in: seen_in.clone(), at_holder, input }));
    }
    let here = |name: Name, input: NodeInput| Read { name, seen_in: loc.body.clone(), at_holder: false, input };
    for arg in args(statement).into_iter().flatten() {
        if let Arg::After { refs, .. } = arg {
            for reference in refs {
                if let OrderRef::Value(Operand::Path(path)) = reference {
                    found.push(here(path.first, NodeInput::After));
                }
            }
        }
    }
    let notifiers = sources(statement).into_iter().filter(|(_, name)| crate::panel::exists(edit, edit.text(*name)).is_err());
    found.extend(notifiers.map(|(_, name)| here(name, NodeInput::Source(name))));
    found
}

/// Where the wire that `slot` of the statement at `loc` reads ends, when it ends at a structure from inside (spec 11): the structure, which
/// of its bodies holds the wire, and the carry of a `next`, by which an entry can name that end. None for a wire that ends at a node of its
/// own body.
fn end_inside(function: &Function, statement: &Statement, loc: &Loc, slot: Slot) -> Option<(Id, usize, Option<Name>)> {
    let next = match &statement.kind {
        StatementKind::Binding { targets, .. } if slot == Slot::Value => targets.iter().find_map(|target| match target {
            Target::Next(_, carry) => Some(*carry),
            Target::Name(..) | Target::Skip(_) => None,
        }),
        _ => None,
    };
    if let Slot::Yield { arm, .. } = slot {
        return Some((statement.id, arm, None));
    }
    if next.is_none() && !matches!(slot, Slot::Collect | Slot::Until) {
        return None;
    }
    let (last, around) = loc.body.split_last()?;
    let holder = scope::body(function, around)?.statements.get(last.stmt)?;
    Some((holder.id, last.sub, next))
}

/// Where the wire of an entry ends at a structure from inside.
#[derive(Clone, Copy)]
pub(crate) struct InsideEnd {
    /// The value that the entry names, by its index among those of the function.
    pub value: usize,
    /// Which body of the structure holds the wire.
    pub sub: usize,
    /// Whether the end reads the wire by the name that the entry gives it, not by another name of the wire ([`Bindings::wires`]).
    pub by_its_name: bool,
}

/// A structure, the name where an entry starts, and the input that the entry names after the structure, which only a `next` has.
type AtStructure = (Id, Name, Option<Name>);

/// The wires that end at a structure from inside ([`end_inside`]), for the entries that name them: the points of such a wire are in the frame of
/// the structure (spec 11).
#[derive(Default)]
pub(crate) struct InsideEnds {
    /// At first for the names that the ends read, then for each other name asked about.
    found: RefCell<HashMap<AtStructure, Option<InsideEnd>>>,
    /// By the structure and the input, the wires that end there, each with the first of the bodies that hold it.
    ends: HashMap<(Id, Option<Name>), HashMap<usize, usize>>,
    /// The wires of each name, each with the value of that name that an entry names there: whether it goes after the others, and its index.
    named: HashMap<Name, HashMap<usize, (bool, usize)>>,
}

impl InsideEnds {
    /// `wires`: [`Bindings::wires`]. Several values of one name can reach the ends of one structure, and an entry has one of them. For a name that
    /// an end reads, that is the last value read there that `goes_first` takes, else the first one read. For another name, it is the
    /// first of the values of that name on a wire that ends there that `goes_first` takes, else the first of them.
    pub fn of(function: &Function, bindings: &Bindings, wires: &HashMap<usize, usize>, goes_first: impl Fn(usize) -> bool) -> InsideEnds {
        let mut found: HashMap<AtStructure, Option<InsideEnd>> = HashMap::new();
        let mut ends: HashMap<(Id, Option<Name>), HashMap<usize, usize>> = HashMap::new();
        let mut names = Vec::new();
        for loc in scope::all(function) {
            let Some(statement) = scope::statement(function, &loc) else { continue };
            for (slot, seen_in) in slots(statement, &loc) {
                let Some((structure, sub, next)) = end_inside(function, statement, &loc, slot) else { continue };
                if let Some(read) = operand(statement, slot) {
                    read_names(read, false, &mut names);
                }
                for name in names.drain(..) {
                    let Some(value) = bindings.read(name, &seen_in) else { continue };
                    let end = InsideEnd { value, sub, by_its_name: true };
                    for input in [None, next] {
                        let known = found.entry((structure, name, input)).or_insert(Some(end));
                        if goes_first(value) {
                            *known = Some(end);
                        }
                        if let Some(wire) = wires.get(&value) {
                            ends.entry((structure, input)).or_default().entry(*wire).or_insert(sub);
                        }
                    }
                }
            }
        }
        let mut named: HashMap<Name, HashMap<usize, (bool, usize)>> = HashMap::new();
        for (id, value) in bindings.values.iter().enumerate() {
            let Some(wire) = wires.get(&id) else { continue };
            let rank = (!goes_first(id), id);
            named.entry(value.name).or_default().entry(*wire).and_modify(|first| *first = rank.min(*first)).or_insert(rank);
        }
        InsideEnds { found: RefCell::new(found), ends, named }
    }

    /// Where the wire of the entry `from -> to` ends when it ends at `structure` from inside. None for an entry that numbers its input: no such
    /// end has a number.
    pub fn end(&self, structure: Id, from: &TerminalRef, to: &TerminalRef) -> Option<InsideEnd> {
        let input = match to.terminal {
            None => None,
            Some(terminal) => Some(terminal.name()?),
        };
        if from.node.is_label {
            return None;
        }
        let name = from.node.name;
        *self.found.borrow_mut().entry((structure, name, input)).or_insert_with(|| self.by_the_wire(structure, name, input))
    }

    /// [`InsideEnds::end`] for a name that no end of the structure reads: another one of a wire that ends there.
    fn by_the_wire(&self, structure: Id, name: Name, input: Option<Name>) -> Option<InsideEnd> {
        let (ends, wires) = (self.ends.get(&(structure, input))?, self.named.get(&name)?);
        // Through the shorter list, as in `OutputWires::ends_at`. The least of them counts, whatever the order of the two maps.
        let end = |wire: &usize| Some((*wires.get(wire)?, *ends.get(wire)?));
        let first = if ends.len() < wires.len() { ends.keys().filter_map(end).min() } else { wires.keys().filter_map(end).min() };
        first.map(|((_, value), sub)| InsideEnd { value, sub, by_its_name: false })
    }
}

/// How many places of the file [`names_read`] and [`labels_read`] pass in a statement: its targets, the values that it reads, the elements of
/// an array each, and what its `after:` names. The source of an arm is left to [`OutputWires::pays_for`], which counts each body.
fn places_in(statement: &Statement) -> usize {
    fn values_in(operand: &Operand) -> usize {
        match operand {
            Operand::Array(_, values) => 1 + values.iter().map(values_in).sum::<usize>(),
            _ => 1,
        }
    }
    let targets = match &statement.kind {
        StatementKind::Binding { targets, .. } => targets.len(),
        _ => 0,
    };
    let anywhere = Loc { body: Vec::new(), index: 0 };
    let values = slots(statement, &anywhere).into_iter().filter_map(|(slot, _)| operand(statement, slot)).map(values_in);
    let waits = args(statement).into_iter().flatten().map(|arg| match arg {
        Arg::After { refs, .. } => refs.len(),
        Arg::Value { .. } => 0,
    });
    targets + values.sum::<usize>() + waits.sum::<usize>()
}

/// The labels from which a wire reaches a statement: those that its `after:` names, and its own when its output goes to `next x` (spec 11).
fn labels_read(statement: &Statement) -> Vec<(Name, NodeInput)> {
    let mut found = Vec::new();
    for arg in args(statement).into_iter().flatten() {
        if let Arg::After { refs, .. } = arg {
            found.extend(refs.iter().filter_map(|reference| match reference {
                OrderRef::Label(label) => Some((label.name, NodeInput::After)),
                OrderRef::Value(_) => None,
            }));
        }
    }
    if let (Some(label), StatementKind::Binding { targets, value }) = (statement.label, &statement.kind)
        && !matches!(value, Rhs::Operand(_))
    {
        found.extend(targets.iter().filter_map(|target| match target {
            Target::Next(_, carry) => Some((label.name, NodeInput::Next(*carry))),
            Target::Name(..) | Target::Skip(_) => None,
        }));
    }
    found
}

/// The name of a value and that of an output, with the place of an element of the array that gives that output, when an entry numbers one.
type ToOutput = (Name, Name, Option<u32>);

/// Which `wire` entries end at an output of the function that has the name of a node too. The wires of the outputs are found once, for
/// the first entry that needs them, and what a node reads once, for the first entry that asks about that node. What is found for a pair of
/// names, or for a name and a node, is kept, so that many entries stay near linear. [`Namesakes`] walks its nodes apart.
pub(crate) struct OutputWires<'e> {
    edit: &'e Edit,
    judge: &'e dyn Judge,
    function: &'e Function,
    outputs: HashSet<Name>,
    /// The entries of a value that have a terminal and end at the name of an output.
    with_terminal: Vec<(TerminalRef, TerminalRef)>,
    /// The notches that the entries place, each a wire into its structure whether or not something inside reads it (spec 11).
    notches: Vec<(NodeRef, Name)>,
    found: OnceCell<Found>,
    /// [`OutputWires::wires_with_terminal`].
    wires_with_terminal: OnceCell<HashMap<Name, HashSet<usize>>>,
    /// What an element of the array of an output takes, by its place, found for the first entry that numbers it.
    elements: RefCell<HashMap<(Name, u32), Sources>>,
    /// Whether a value, by its name, is on the wire of an output, or on that of an element of its array.
    on_the_wire: RefCell<HashMap<ToOutput, bool>>,
    nodes: RefCell<HashMap<Loc, NodeReads<'e>>>,
    /// By the text of its call; none for a callee that the check does not resolve. The judge is asked once for each.
    callees: RefCell<HashMap<String, Option<Rc<Callee>>>>,
    /// The arguments of each call, by the id of its statement.
    arguments: RefCell<HashMap<Id, Rc<[Argument]>>>,
    /// What is left of the work of [`Namesakes`], one budget for all the names of nodes. At 0, no further entry is given a node.
    work: Cell<usize>,
}

struct Callee {
    kind: Kind,
    inputs: Inputs,
    /// Each of `inputs`, in their order.
    parameters: Vec<Parameter>,
}

impl Callee {
    fn of(edit: &Edit, callable: Callable) -> Callee {
        let inputs = Inputs::of(callable.inputs);
        let parameter = |(at, input): (usize, &Input)| match edit.names.find(&input.name) {
            Some(name) => Parameter::Named(name),
            // In a signature under repair, two parameters of one name are one input.
            None => Parameter::Unwritten(inputs.places.get(&input.name).copied().unwrap_or(at)),
        };
        let parameters = inputs.list.iter().enumerate().map(parameter).collect();
        Callee { kind: callable.kind, inputs, parameters }
    }
}

/// A parameter of a callee, the same whether an argument fills it by its name or by its position. It does not hold its text, which many
/// arguments would hold again.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Parameter {
    Named(Name),
    /// A parameter whose name the file does not hold, so that no argument and no entry can name it, by its rank in the signature.
    Unwritten(usize),
}

/// An argument of a call.
struct Argument {
    /// Whether it reads no value, whatever value has its name (R-1, R-5).
    no_value: bool,
    /// The input that it fills. None for an `after:`, for an argument past the last parameter, and for one by position to an unknown callee.
    input: Option<Filled<Parameter>>,
}

struct Found {
    bindings: Bindings,
    /// [`Bindings::wires`].
    wires: HashMap<usize, usize>,
    /// The wires of the values that each name binds, in every body.
    named: HashMap<Name, HashSet<usize>>,
    /// What the first line of each output gives it; none for an output that no line gives.
    given: HashMap<Name, Given>,
    /// [`elements`].
    elements: HashSet<Name>,
    /// The order wire that starts at each label, known by an index past those of the values, and how deep the body of the label is.
    labels: HashMap<Name, (usize, usize)>,
    /// The names of the values that a notch of `layout` has enter each structure, by the id of its statement.
    entered: HashMap<Id, HashSet<Name>>,
}

/// What an output takes.
struct Given {
    /// The line that gives it, and its value, by its index among those of the function.
    line: Loc,
    value: usize,
    /// What that line reads, or the output itself when a node gives it.
    sources: Sources,
    /// Whether its line is an array, whose elements an entry can number.
    array: bool,
}

/// The wires that an operand reads, and the names by which it reads them, one that nothing binds there included, in a file under repair.
#[derive(Default)]
struct Sources {
    wires: HashSet<usize>,
    names: HashSet<Name>,
}

impl Sources {
    fn of(operand: &Operand, seen_in: &[Step], bindings: &Bindings, wires: &HashMap<usize, usize>) -> Sources {
        let mut read = Vec::new();
        read_names(operand, false, &mut read);
        let values = read.iter().filter_map(|name| bindings.read(*name, seen_in));
        Sources { wires: values.filter_map(|value| wires.get(&value).copied()).collect(), names: read.into_iter().collect() }
    }

    /// What the line at `loc` gives the output whose value is `id`: what the line reads, or the output itself when a node gives it, also when an
    /// input has its name (R-2). With whether the line is an array.
    fn of_an_output(function: &Function, loc: &Loc, id: usize, bindings: &Bindings, wires: &HashMap<usize, usize>) -> (Sources, bool) {
        match scope::statement(function, loc).map(|line| &line.kind) {
            Some(StatementKind::Binding { value: Rhs::Operand(operand), .. }) => {
                (Sources::of(operand, &loc.body, bindings, wires), matches!(operand, Operand::Array(..)))
            }
            _ => {
                let names = bindings.values.get(id).map(|value| value.name).into_iter().collect();
                (Sources { wires: wires.get(&id).copied().into_iter().collect(), names }, false)
            }
        }
    }
}

/// What a node reads of the wires that end at it.
#[derive(Default)]
struct NodeReads<'e> {
    /// The names it reads, those that the judge can find to be no value included.
    names: HashSet<Name>,
    wires: HashMap<usize, WireReads<'e>>,
    /// Whether the entry of a name that it reads ends at it ([`OutputWires::ends_at`]).
    ends: HashMap<Name, bool>,
}

impl NodeReads<'_> {
    /// The wires of `wires` that the node reads, through the shorter list: many bodies can bind one name, and a large node can read many wires.
    fn wires_among(&self, wires: &HashSet<usize>) -> Vec<usize> {
        if self.wires.len() < wires.len() {
            self.wires.keys().copied().filter(|wire| wires.contains(wire)).collect()
        } else {
            wires.iter().copied().filter(|wire| self.wires.contains_key(wire)).collect()
        }
    }
}

#[derive(Default)]
struct WireReads<'e> {
    reads: Vec<WireRead<'e>>,
    /// What the judge leaves of `reads`, asked for the first entry of this wire.
    taken: OnceCell<Taken>,
}

/// How a node reads a wire, by one of the names of the wire.
struct WireRead<'e> {
    name: Name,
    input: NodeInput,
    /// The call and the index of its argument, when the judge says whether that argument is a value.
    asked: Option<(&'e Statement, usize)>,
}

impl WireRead<'_> {
    /// At the edge of a structure, the name that enters: each name of a value enters by a wire of its own (spec 11).
    fn enters(&self) -> Option<Name> {
        (self.input == NodeInput::Edge).then_some(self.name)
    }
}

/// What a node takes of one wire: the names by which it reads it, and at how many inputs.
struct Taken {
    names: HashSet<Name>,
    named: usize,
    unnamed: usize,
}

impl<'e> OutputWires<'e> {
    /// `entries`: all those of `layout`.
    pub fn of<'i>(
        edit: &'e Edit,
        judge: &'e dyn Judge,
        function: &'e Function,
        entries: impl IntoIterator<Item = &'i LayoutItem>,
    ) -> OutputWires<'e> {
        let outputs = scope::output_names(function);
        let (mut with_terminal, mut notches) = (Vec::new(), Vec::new());
        for item in entries {
            match &item.kind {
                LayoutKind::Wire { from, to, .. }
                    if to.terminal.is_some() && !from.node.is_label && !to.node.is_label && outputs.contains(&to.node.name) =>
                {
                    with_terminal.push((*from, *to));
                }
                LayoutKind::Notch { node, value, .. } => notches.push((*node, *value)),
                _ => {}
            }
        }
        OutputWires {
            edit,
            judge,
            function,
            outputs,
            with_terminal,
            notches,
            found: OnceCell::new(),
            wires_with_terminal: OnceCell::new(),
            elements: RefCell::default(),
            on_the_wire: RefCell::default(),
            nodes: RefCell::default(),
            callees: RefCell::default(),
            arguments: RefCell::default(),
            work: Cell::new(edit.size().saturating_mul(WORK_PER_PLACE).max(MIN_WORK)),
        }
    }

    /// Takes `cost`, that of a whole list before it is read, from the budget. When less is left, gives false and leaves 0.
    fn spend(&self, cost: usize) -> bool {
        let left = self.work.get().checked_sub(cost);
        self.work.set(left.unwrap_or_default());
        left.is_some()
    }

    /// Spends what `walks` walks of the line of a node cost ([`Found::node_reads`]), before the first: each statement in it, and each place
    /// that a walk passes there, whether it reads a name or not.
    fn pays_for(&self, line: &Statement, walks: usize) -> bool {
        let mut pending = vec![line];
        while let Some(statement) = pending.pop() {
            let bodies = scope::subs(statement);
            if !self.spend((bodies.len() + places_in(statement) + 1).saturating_mul(walks)) {
                return false;
            }
            pending.extend(bodies.into_iter().flat_map(|(body, _)| &body.statements));
        }
        true
    }

    /// The nodes of `nodes`, all those that an entry can mean by their one name, for the entries that end at one of them.
    pub fn namesakes<'n>(&self, nodes: &'n [Loc]) -> Namesakes<'_, 'e, 'n> {
        let lines: Vec<Option<&'e Statement>> = nodes.iter().map(|node| scope::statement(self.function, node)).collect();
        let name = lines.first().copied().flatten().and_then(scope::line_name);
        let named_as_an_output = name.is_some_and(|name| self.outputs.contains(&name));
        // For an output of that name, `ends_at` can walk a node once more.
        let walks = if named_as_an_output { 2 } else { 1 };
        // All the nodes or none: beside a node that is not read, an entry that designates several wires would seem to designate one.
        let read = if lines.iter().flatten().all(|line| self.pays_for(line, walks)) { nodes } else { &[] };
        let reads: Vec<NodeReads<'e>> = read.iter().map(|node| self.node_reads(node)).collect();
        let mut readers: HashMap<usize, Vec<usize>> = HashMap::new();
        for (at, node) in reads.iter().enumerate() {
            for wire in node.wires.keys() {
                readers.entry(*wire).or_default().push(at);
            }
        }
        Namesakes { outputs: self, nodes, lines, reads, readers, reached: HashMap::new() }
    }

    /// Whether the entry `from -> to` ends at the output of the function that has the name of `to`, not at `node`, a line of that name.
    /// `from` names, in some body, the wire that goes there, by the line `y = m`, a field of it (`y = m.low`) or an element of
    /// `y = [m, …]`, or the output `y` of a node (spec 11). When that line takes the wire by another name alone, the entry ends at
    /// `node` if [`OutputWires::ends_at`] says so, unless the entry numbers an element of the output or `node` gives the output.
    /// Without a `node`, whether it ends at the output whatever the nodes read.
    pub fn takes(&self, from: &TerminalRef, to: &TerminalRef, node: Option<&Loc>) -> bool {
        self.takes_by_name(from, to).unwrap_or_else(|| {
            let (value, output, found) = (from.node.name, to.node.name, self.found());
            let gives = |node: &Loc| found.given.get(&output).is_some_and(|given| *node == given.line);
            node.is_some_and(|node| gives(node) || !self.ends_at(found, value, output, node))
        })
    }

    /// [`OutputWires::takes`] where it is the same for every line of the name of `to`; none where it depends on what the line reads.
    pub fn takes_by_name(&self, from: &TerminalRef, to: &TerminalRef) -> Option<bool> {
        let (value, output) = (from.node.name, to.node.name);
        let place = match to.terminal {
            None => None,
            Some(Terminal::Place(place)) => Some(place),
            Some(Terminal::Name(_) | Terminal::Value { .. }) => return Some(false),
        };
        if from.node.is_label || to.node.is_label || !self.outputs.contains(&output) {
            return Some(false);
        }
        let found = self.found();
        let Some(given) = found.given.get(&output) else { return Some(place.is_none() && value == output) };
        let mut elements = self.elements.borrow_mut();
        let sources = self.sources_at(&mut elements, given, output, place);
        if sources.names.contains(&value) {
            return Some(true);
        }
        let shared = || found.named.get(&value).is_some_and(|wires| !wires.is_disjoint(&sources.wires));
        let on_the_wire = *self.on_the_wire.borrow_mut().entry((value, output, place)).or_insert_with(shared);
        (place.is_some() || !on_the_wire).then_some(on_the_wire)
    }

    /// What the output `output` takes, or the element of its array at `place`, which is read once for all the entries: `elements` is
    /// [`OutputWires::elements`].
    fn sources_at<'s>(&self, elements: &'s mut HashMap<(Name, u32), Sources>, given: &'s Given, output: Name, place: Option<u32>) -> &'s Sources {
        let Some(place) = place else { return &given.sources };
        let found = self.found();
        elements.entry((output, place)).or_insert_with(|| self.element(found, &given.line, place, &found.wires))
    }

    /// What the element at `place` of the array at `line` reads, with the arrays in it; nothing for another line, and past its elements. `wires`:
    /// the wires of the values, as [`Bindings::wires`] gives them.
    fn element(&self, found: &Found, line: &Loc, place: u32, wires: &HashMap<usize, usize>) -> Sources {
        let Some(StatementKind::Binding { value: Rhs::Operand(Operand::Array(_, values)), .. }) =
            scope::statement(self.function, line).map(|line| &line.kind)
        else {
            return Sources::default();
        };
        let element = usize::try_from(place).ok().and_then(|place| values.get(place));
        element.map(|element| Sources::of(element, &line.body, &found.bindings, wires)).unwrap_or_default()
    }

    /// The line that gives the output `output`, and whether it is an array; none for a name of no output, and for an output that no line gives.
    pub fn given_by(&self, output: Name) -> Option<(&Loc, bool)> {
        let found = self.outputs.contains(&output).then(|| self.found())?;
        found.given.get(&output).map(|given| (&given.line, given.array))
    }

    /// The output where the entry `from -> to` ends, and the place there of an element of its array: the one that the value of the entry gives,
    /// when the entry numbers none. None for an entry that ends at no output, or names an input.
    pub fn end_given(&self, from: &TerminalRef, to: &TerminalRef) -> Option<(Name, Option<u32>)> {
        let (line, is_array) = self.given_by(to.node.name)?;
        let place = match to.terminal {
            None => None,
            Some(Terminal::Place(place)) => Some(place),
            Some(Terminal::Name(_) | Terminal::Value { .. }) => return None,
        };
        if !self.takes(from, to, Some(line)) {
            return None;
        }
        if place.is_some() || !is_array {
            return Some((to.node.name, place));
        }
        let count = match scope::statement(self.function, line).map(|line| &line.kind) {
            Some(StatementKind::Binding { value: Rhs::Operand(Operand::Array(_, values)), .. }) => values.len(),
            _ => 0,
        };
        if !self.spend(count) {
            return None;
        }
        let numbered = |place: &u32| self.takes(from, &TerminalRef { terminal: Some(Terminal::Place(*place)), ..*to }, Some(line));
        let mut places = (0..u32::try_from(count).unwrap_or(u32::MAX)).filter(numbered);
        let first = places.next();
        Some((to.node.name, first.filter(|_| places.next().is_none())))
    }

    /// The wires that start at the lines that `is_start` takes: a line that only gives a second name starts none.
    pub fn started_at(&self, is_start: &dyn Fn(&Loc) -> bool) -> HashSet<usize> {
        let Found { bindings, wires, .. } = self.found();
        let starts =
            |value: &Value| matches!(&value.bound, Bound::Line(loc, _) if is_start(loc)) && bindings.second_name_of(self.function, value).is_none();
        bindings.values.iter().enumerate().filter(|(_, value)| starts(value)).filter_map(|(id, _)| wires.get(&id).copied()).collect()
    }

    /// The value that the line of the output `output` gives it, by its index among those of the function. A reader of the name does not see that
    /// value when an input has the name too (R-2).
    pub fn value_given(&self, output: Name) -> Option<usize> {
        let found = self.outputs.contains(&output).then(|| self.found())?;
        found.given.get(&output).map(|given| given.value)
    }

    /// Whether the value `id`, by its index among those of the function, is on a wire that the output `output` takes.
    pub fn is_taken(&self, id: usize, output: Name) -> bool {
        self.wire_of(id).is_some_and(|wire| self.takes_wire(wire, output))
    }

    /// Whether the output `output` takes the wire `wire`, or an element of its array does.
    pub fn takes_wire(&self, wire: usize, output: Name) -> bool {
        self.found().given.get(&output).is_some_and(|given| given.sources.wires.contains(&wire))
    }

    /// The index of `value` among those of the function, also of one that no reader of its name sees (R-2).
    pub fn id_of(&self, value: &Value) -> Option<usize> {
        self.found().bindings.values.iter().position(|other| other.name == value.name && other.bound == value.bound)
    }

    /// The wire of the value `id`, by its index among those of the function ([`Bindings::wires`]).
    pub fn wire_of(&self, id: usize) -> Option<usize> {
        self.found().wires.get(&id).copied()
    }

    /// [`InsideEnds::of`] for the function.
    pub fn inside_ends(&self, goes_first: impl Fn(usize) -> bool) -> InsideEnds {
        let Found { bindings, wires, .. } = self.found();
        InsideEnds::of(self.function, bindings, wires, goes_first)
    }

    /// The value that `name` reads in the body `frame` ([`Bindings::read`]).
    pub fn value_read(&self, name: Name, frame: &[Step]) -> Option<usize> {
        self.found().bindings.read(name, frame)
    }

    /// The wires once a command has put other nodes in the place of the lines that `is_gone` takes, with those inside them: for the entries that
    /// end at an output.
    pub fn once_gone<'g>(&self, is_gone: &'g dyn Fn(&Loc) -> bool) -> WiresLeft<'_, 'e, 'g> {
        let values = &self.found().bindings.values;
        let wires = self.found().bindings.wires_without(self.function, is_gone);
        let (mut named, mut named_before): (HashMap<Name, HashSet<usize>>, HashMap<Name, HashSet<usize>>) = Default::default();
        for (id, value) in values.iter().enumerate() {
            let goes = match &value.bound {
                Bound::Line(loc, _) | Bound::Head(loc, _) => is_gone(loc),
                Bound::Input => false,
            };
            if !goes {
                named.entry(value.name).or_default().extend(wires.get(&id));
                named_before.entry(value.name).or_default().extend(self.found().wires.get(&id));
            }
        }
        let is_split = wires != self.found().wires;
        let (taken, read, known) = (HashMap::new(), HashMap::new(), HashMap::new());
        WiresLeft { outputs: self, is_gone, wires, is_split, named, named_before, taken, read, known }
    }

    /// Pays for the walk of `node` that [`OutputWires::takes`] makes for the first entry whose end depends on what the node reads. False past
    /// the budget of [`Namesakes`], at once when nothing is left of it.
    pub fn affords(&self, node: &Loc) -> bool {
        let pays = || self.work.get() > 0 && scope::statement(self.function, node).is_some_and(|line| self.pays_for(line, 1));
        self.nodes.borrow().contains_key(node) || pays()
    }

    /// The nodes of `nodes`, all of one name, that read each name: where an entry of that name can end, when [`OutputWires::takes_by_name`]
    /// does not say. Each node is walked once, and the judge is not asked, so [`OutputWires::takes`] still decides for each node.
    pub fn readers<'n>(&self, nodes: &[&'n Loc]) -> HashMap<Name, Vec<&'n Loc>> {
        let mut known = self.nodes.borrow_mut();
        let mut readers: HashMap<Name, Vec<&Loc>> = HashMap::new();
        for &node in nodes {
            let reads = known.entry(node.clone()).or_insert_with_key(|node| self.node_reads(node));
            for name in &reads.names {
                readers.entry(*name).or_default().push(node);
            }
        }
        readers
    }

    /// The wire of the value that `name` reads in the body `frame` ([`Bindings::wires`]).
    pub fn wire_read(&self, name: Name, frame: &[Step]) -> Option<usize> {
        self.wire_of(self.value_read(name, frame)?)
    }

    fn found(&self) -> &Found {
        self.found.get_or_init(|| Found::of(self.edit, self.function, &self.outputs, &self.notches))
    }

    /// What the line at `node` reads as a node, nothing when it is none. A line that only gives a new name or reads a field is no node in any
    /// body (spec 5.1, 11), and a path that is a variant reads no value. Another line that only holds an operand is no node when it gives an
    /// output (R-4), which only a line of the body of the function does (R-2): in an arm or a loop, an array of that name is a node (R-3).
    fn node_reads(&self, node: &Loc) -> NodeReads<'e> {
        self.node_reads_on(node, &self.found().wires)
    }

    /// [`OutputWires::node_reads`], where each value is on the wire that `wires` gives it.
    fn node_reads_on(&self, node: &Loc, wires: &HashMap<usize, usize>) -> NodeReads<'e> {
        let Some(line) = scope::statement(self.function, node) else { return NodeReads::default() };
        let reads_nothing = match &line.kind {
            StatementKind::Binding { value: Rhs::Operand(Operand::Path(_)), .. } => true,
            StatementKind::Binding { value: Rhs::Operand(_), .. } => scope::gives_an_output(node, line, &self.outputs),
            _ => false,
        };
        if reads_nothing { NodeReads::default() } else { self.found().node_reads(self.edit, node, line, wires) }
    }

    /// The arguments of the call of `statement`, none for another line. The judge is asked for its callee as the check resolves it: a
    /// search for a callee that the check does not know can cost a check of the project.
    fn arguments(&self, statement: &Statement) -> Rc<[Argument]> {
        if let Some(known) = self.arguments.borrow().get(&statement.id) {
            return Rc::clone(known);
        }
        let (StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. }) = &statement.kind else { return Rc::from([]) };
        let ask = |text: &String| {
            let callable = self.judge.resolved(&self.edit.path, text)?;
            Some(Rc::new(Callee::of(self.edit, callable)))
        };
        let callee = self.callees.borrow_mut().entry(edit_node_text(self.edit, call)).or_insert_with_key(ask).clone();
        let non_values = callee.as_ref().map(|callee| args_among(self.edit, call, &callee.inputs, Input::takes_no_value)).unwrap_or_default();
        let variadic_at = callee.as_ref().and_then(|callee| callee.inputs.list.iter().position(|input| input.variadic));
        let mut position = 0;
        let argument = |(index, arg): (usize, &Arg)| {
            let input = match arg {
                Arg::Value { name: Some(name), .. } => Some(Filled::Parameter(Parameter::Named(*name))),
                Arg::Value { name: None, .. } => {
                    position += 1;
                    let rank = position - 1;
                    callee.as_ref().and_then(|callee| filled_by(callee.kind, variadic_at, rank).with(|at| callee.parameters.get(at).copied()))
                }
                Arg::After { .. } => None,
            };
            Argument { no_value: non_values.contains(&index), input }
        };
        let found: Rc<[Argument]> = call.args.iter().enumerate().map(argument).collect();
        self.arguments.borrow_mut().insert(statement.id, Rc::clone(&found));
        found
    }

    /// Whether what `read` reads is a value, not a unit, a category or an element of its name.
    fn is_value(&self, read: &WireRead<'_>) -> bool {
        !read.asked.is_some_and(|(call, index)| self.arguments(call).get(index).is_some_and(|argument| argument.no_value))
    }

    /// Whether the entry `value -> output`, without a terminal, follows the label of `node`, which then tells it from the output (spec 11):
    /// the node reads the value by that name, no entry with a terminal takes that wire to a node of the name, and the value reaches one
    /// input of the node in all, or exactly one without a name. When the node reads another value of the name than the output takes, two wires
    /// match the entry, and an input of the node that has a name leaves it to the output, which has none. Beside such an entry with a terminal, two entries could name one wire
    /// (`LC5007`). With more inputs, the label could name several wires (`LC5006`). The elements of an array count as one input. `check` also
    /// counts one value given several times to a variant or to a variadic parameter as one wire. Which parameter an argument fills is not
    /// asked here, so each argument counts, and such an entry stays at the output.
    fn ends_at(&self, found: &Found, value: Name, output: Name, node: &Loc) -> bool {
        let Some(wires) = found.named.get(&value) else { return false };
        let with_terminal = self.wires_with_terminal(found).get(&output);
        let mut nodes = self.nodes.borrow_mut();
        let node = nodes.entry(node.clone()).or_insert_with_key(|node| self.node_reads(node));
        if !node.names.contains(&value) {
            return false;
        }
        if let Some(known) = node.ends.get(&value) {
            return *known;
        }
        let read = node.wires_among(wires);
        let named_already = with_terminal.is_some_and(|named| read.iter().any(|wire| named.contains(wire)));
        let ends = !named_already && {
            let taken: Vec<&Taken> = read.iter().filter_map(|wire| node.wires.get(wire)).map(|wire| wire.taken(self)).collect();
            let named: usize = taken.iter().map(|wire| wire.named).sum();
            let unnamed: usize = taken.iter().map(|wire| wire.unnamed).sum();
            let at_output = || found.given.get(&output).is_some_and(|given| read.iter().any(|wire| given.sources.wires.contains(wire)));
            taken.iter().any(|wire| wire.names.contains(&value)) && (unnamed == 1 || (unnamed == 0 && named == 1 && at_output()))
        };
        node.ends.insert(value, ends);
        ends
    }

    /// The wires of the entries with a terminal that end at a node, by the name of that node, which is that of an output.
    fn wires_with_terminal(&self, found: &Found) -> &HashMap<Name, HashSet<usize>> {
        self.wires_with_terminal.get_or_init(|| {
            let mut wires: HashMap<Name, HashSet<usize>> = HashMap::new();
            let mut seen = HashSet::new();
            for (from, to) in &self.with_terminal {
                let (value, output) = (from.node.name, to.node.name);
                if !self.takes(from, to, None) && seen.insert((value, output)) {
                    wires.entry(output).or_default().extend(found.named.get(&value).into_iter().flatten());
                }
            }
            wires
        })
    }
}

/// The wires of a function once some of its lines have gone ([`OutputWires::once_gone`]). What takes the place of a line gives each of its values a
/// wire of its own, under the name that the value had: `check` then reads an entry against these wires (spec 11). What is found for a pair of
/// names, or for an output, is kept, so that many entries stay near linear.
pub(crate) struct WiresLeft<'o, 'e, 'g> {
    outputs: &'o OutputWires<'e>,
    is_gone: &'g dyn Fn(&Loc) -> bool,
    wires: HashMap<usize, usize>,
    /// Whether a line that goes gave a second name, so that some values are on another wire than before.
    is_split: bool,
    /// The wires of the values that stay, by their names.
    named: HashMap<Name, HashSet<usize>>,
    /// The same, each wire as it was with the lines that go.
    named_before: HashMap<Name, HashSet<usize>>,
    /// The wires that each output takes, or the element of its array at a place.
    taken: HashMap<(Name, Option<u32>), HashSet<usize>>,
    /// The wires that each node reads.
    read: HashMap<Loc, HashSet<usize>>,
    known: HashMap<ToOutput, Option<bool>>,
}

impl WiresLeft<'_, '_, '_> {
    /// Whether a value that stays gives the name of `from` to a wire that the node at `node` reads, by any name: an entry from there to that node
    /// can name that wire. False past the budget of [`Namesakes`].
    pub fn reaches(&self, from: &TerminalRef, node: &Loc) -> bool {
        let Some(wires) = self.named_before.get(&from.node.name).filter(|_| self.outputs.affords(node)) else { return false };
        let mut nodes = self.outputs.nodes.borrow_mut();
        !nodes.entry(node.clone()).or_insert_with_key(|node| self.outputs.node_reads(node)).wires_among(wires).is_empty()
    }

    /// Whether the entry `from -> to`, which ends at the node at `node`, or at an output, named its wire through a line that goes: a value that
    /// stays gave it that name before, and names another wire after. False past the budget of [`Namesakes`].
    pub fn loses(&mut self, from: &TerminalRef, to: &TerminalRef, node: Option<&Loc>) -> bool {
        if !self.is_split || from.node.is_label {
            return false;
        }
        let Some(node) = node.filter(|node| !self.outputs.takes(from, to, Some(*node))) else {
            // An output whose line goes is still given under its own name, whatever an input of that name is (R-2).
            let by_its_name = from.node.name == to.node.name && self.outputs.given_by(to.node.name).is_some_and(|(line, _)| (self.is_gone)(line));
            return !by_its_name && self.names(from, to) == Some(false);
        };
        if !self.reaches(from, node) {
            return false;
        }
        let read = match self.read.entry(node.clone()) {
            Entry::Occupied(known) => known.into_mut(),
            Entry::Vacant(free) => {
                if !scope::statement(self.outputs.function, node).is_some_and(|line| self.outputs.pays_for(line, 1)) {
                    return false;
                }
                free.insert(self.outputs.node_reads_on(node, &self.wires).wires.into_keys().collect())
            }
        };
        self.named.get(&from.node.name).is_some_and(|wires| wires.is_disjoint(read))
    }

    /// Whether the entry `from -> to`, which ends at an output, names the wire of that output by a value that stays. None when no value has the
    /// name on that wire before the lines go, in a file under repair, or when no line gives the output.
    pub fn names(&mut self, from: &TerminalRef, to: &TerminalRef) -> Option<bool> {
        let place = match to.terminal {
            Some(Terminal::Place(place)) => Some(place),
            _ => None,
        };
        let (value, output) = (from.node.name, to.node.name);
        if let Some(known) = self.known.get(&(value, output, place)) {
            return *known;
        }
        let (outputs, found) = (self.outputs, self.outputs.found());
        let known = found.given.get(&output).and_then(|given| {
            let taken = self.taken.entry((output, place)).or_insert_with(|| match place {
                // The output starts a wire of its own, which no longer reads what the line read.
                _ if (self.is_gone)(&given.line) => self.wires.get(&given.value).copied().into_iter().collect(),
                Some(place) => outputs.element(found, &given.line, place, &self.wires).wires,
                None => Sources::of_an_output(outputs.function, &given.line, given.value, &found.bindings, &self.wires).0.wires,
            });
            let names =
                |named: &HashMap<Name, HashSet<usize>>, taken: &HashSet<usize>| named.get(&value).is_some_and(|wires| !wires.is_disjoint(taken));
            let stays = names(&self.named, taken);
            let mut elements = outputs.elements.borrow_mut();
            let before = outputs.sources_at(&mut elements, given, output, place);
            (stays || names(&found.named, &before.wires)).then_some(stays)
        });
        self.known.insert((value, output, place), known);
        known
    }
}

impl WireReads<'_> {
    fn taken(&self, outputs: &OutputWires<'_>) -> &Taken {
        self.taken.get_or_init(|| {
            let (mut names, mut inputs) = (HashSet::new(), HashSet::new());
            for read in self.reads.iter().filter(|read| outputs.is_value(read)) {
                names.insert(read.name);
                inputs.insert((read.input.unplaced(), read.enters()));
            }
            let unnamed = inputs.iter().filter(|(input, _)| matches!(input, NodeInput::Nameless | NodeInput::Unnamed(_))).count();
            Taken { names, named: inputs.len() - unnamed, unnamed }
        })
    }
}

/// The nodes that an entry can mean by one name, and which of them each entry ends at, read as `check` reads it (spec 11): it counts the
/// wires of all these nodes for one entry, so no node can be asked alone. `check` itself cannot be asked: it judges no entry of a function
/// that has another error, such as a hole, and a command also labels the nodes of a function under repair. A change of `wire_entry` in
/// `labcraft-check` has to be made here too.
pub(crate) struct Namesakes<'o, 'e, 'n> {
    outputs: &'o OutputWires<'e>,
    /// The nodes in order, an outer one before those inside it, with the line of each and what it reads.
    nodes: &'n [Loc],
    lines: Vec<Option<&'e Statement>>,
    reads: Vec<NodeReads<'e>>,
    /// The nodes that each wire reaches, by their places in `nodes`.
    readers: HashMap<usize, Vec<usize>>,
    /// By the name where an entry starts, and whether it is a label.
    reached: HashMap<(Name, bool), Rc<Reached>>,
}

/// Where the wires of one name reach the nodes.
struct Reached {
    /// The only node that they reach.
    alone: Option<usize>,
    /// Each wire with each node that it reaches.
    ends: Vec<(usize, usize)>,
    /// The inputs without a name that they reach.
    unnamed: OnceCell<Matches>,
    /// The inputs that they reach in all.
    all: OnceCell<Matches>,
    inputs: OnceCell<NamedInputs>,
}

/// The inputs that the wires of one name reach, for an entry that names one.
#[derive(Default)]
struct NamedInputs {
    /// By what an entry writes after the node.
    by_terminal: HashMap<Terminal, Matches>,
    /// By the wire that crosses the edge of a structure there.
    crossed: HashMap<usize, Crossed>,
}

/// Where the names of one wire enter structures.
#[derive(Default)]
struct Crossed {
    by_name: HashMap<Name, Matches>,
    /// By any of them, for an entry that writes a name of the wire that does not enter.
    all: Matches,
}

/// The wires that an entry matches ([`Namesakes::designated`]).
pub(crate) struct Designated {
    /// The entry designates a wire when it matches one, and none when it matches none or several (`LC5004`, `LC5006`).
    pub count: usize,
    /// The wire that the entry designates, as [`OutputWires::wire_read`] gives it; none when `count` is not 1.
    pub wire: Option<usize>,
    /// The input that the entry has to name beside its wire: two entries that have the same `wire` and the same `input` designate one wire
    /// (`LC5007`). The edge of a structure is given by the name that enters, whichever name of the wire the entry writes.
    pub input: Option<Terminal>,
    /// The name by which the value enters, when the wire crosses the edge of a structure.
    pub enters: Option<Name>,
    /// How many inputs without a name the wires of its start reach, whatever input it names.
    pub unnamed: usize,
    /// Whether these wires reach the node at all. An argument of an unknown callee has no input that an entry can name.
    pub reaches: bool,
    /// The node where `wire` ends, by its place among those asked about.
    pub node: usize,
}

/// An input of a node, as an entry names it after the node. It holds no text, which many entries would hold again.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum EntryInput {
    Written(Terminal),
    /// The name of a value that enters a structure: at its edge, or as the source of an arm.
    Value(Name),
    /// The argument that this slot holds, whose parameter has a name that the file does not hold yet: [`input_name`] gives its text.
    Unwritten(Slot),
}

/// How many wires match an entry, and the last one, with the node where it ends, and at the edge of a structure the name that enters.
#[derive(Clone, Copy, Default)]
struct Matches {
    count: usize,
    node: usize,
    wire: usize,
    enters: Option<Name>,
}

impl Matches {
    fn add(&mut self, count: usize, node: usize, wire: usize) {
        if count > 0 {
            *self = Matches { count: self.count + count, node, wire, enters: None };
        }
    }

    fn add_all(&mut self, other: Matches) {
        if other.count > 0 {
            *self = Matches { count: self.count + other.count, ..other };
        }
    }

    fn only(self) -> Option<usize> {
        (self.count == 1).then_some(self.node)
    }
}

impl<'n> Namesakes<'_, '_, 'n> {
    /// The node where the entry `from -> to` ends. None when it designates no wire to these nodes, or several, or the wire to the output of
    /// their name ([`OutputWires::takes`]), and past the budget. An entry whose value only one node reads ends there, whatever input
    /// it names.
    pub fn end(&mut self, from: &TerminalRef, to: &TerminalRef) -> Option<&'n Loc> {
        if from.terminal.is_some() || self.outputs.work.get() == 0 {
            return None;
        }
        let reached = self.reached(&from.node)?;
        let at = match (reached.alone, to.terminal) {
            (Some(at), _) => at,
            (None, Some(terminal)) => self.at_input(&reached, terminal)?.only()?,
            // The wire goes to the output of that name too, by an input without a name. Beside the output, a node counts as one with the nodes
            // inside it, which the wire reaches across the edge of the outer node.
            (None, None) if self.outputs.takes_by_name(from, to).is_none() => self.around(&reached.ends)?,
            (None, None) => reached.unnamed.get_or_init(|| self.unnamed_inputs(&reached.ends)).only()?,
        };
        self.nodes.get(at).filter(|node| !self.outputs.takes(from, to, Some(*node)))
    }

    /// The wires that the entry `from -> to` matches. Unlike [`Namesakes::end`], this says whether the entry names one wire of the node
    /// where alone its value goes. None past the budget.
    pub fn designated(&mut self, from: &TerminalRef, to: &TerminalRef) -> Option<Designated> {
        if self.outputs.work.get() == 0 {
            return None;
        }
        let reached = self.reached(&from.node)?;
        // [`Namesakes::end`] stops at the one node that the wires reach, without a walk of what it reads. Each walk made here is paid first.
        let not_made = [reached.unnamed.get().is_none(), reached.all.get().is_none(), to.terminal.is_some() && reached.inputs.get().is_none()];
        let walks = not_made.into_iter().filter(|not_made| *not_made).count();
        if walks > 0 && !self.outputs.spend(self.reads_at(&reached.ends).saturating_mul(walks)) {
            return None;
        }
        let unnamed = *reached.unnamed.get_or_init(|| self.unnamed_inputs(&reached.ends));
        let all = *reached.all.get_or_init(|| self.all_inputs(&reached.ends));
        let matched = match to.terminal {
            _ if from.terminal.is_some() => Matches::default(),
            None if unnamed.count == 1 => unnamed,
            None => all,
            Some(terminal) => self.at_input(&reached, terminal)?,
        };
        // The name of the only input adds nothing, also when another wire of the name of the start reaches the nodes.
        let is_only =
            |wire: usize| self.outputs.spend(self.reads_of(wire, matched.node).len()) && self.all_inputs(&[(wire, matched.node)]).count == 1;
        let adds = all.count > 1 && !(reached.ends.len() > 1 && matched.count == 1 && to.terminal.is_some() && is_only(matched.wire));
        let input = to.terminal.filter(|terminal| adds || terminal.name().is_none());
        let enters = matched.enters.filter(|_| matched.count == 1);
        let input = input.map(|terminal| enters.map_or(terminal, Terminal::Name));
        // Of several wires, the last one depends on the order of a set, and `Matches` names a wire even when none matches.
        let wire = (matched.count == 1).then_some(matched.wire);
        let (count, node) = (matched.count, matched.node);
        Some(Designated { count, wire, input, enters, unnamed: unnamed.count, reaches: !reached.ends.is_empty(), node })
    }

    /// The inputs by which an entry can name the wire `found`, that of the entry `from -> to`, whose input, if any, is the edge of a structure:
    /// one, or the first `most` places of a value given several times to an array or to a variadic parameter, which count as one wire (spec 11).
    /// The edge is given by the name of the entry, then by the name that enters. No input for an end that no entry
    /// can name, as a `yield`. None past the budget.
    pub fn inputs(&self, from: &TerminalRef, to: &TerminalRef, found: &Designated, most: usize) -> Option<Vec<EntryInput>> {
        let Some(wire) = found.wire else { return Some(Vec::new()) };
        if !self.outputs.spend(self.reads_of(wire, found.node).len()) {
            return None;
        }
        let named = self.values(wire, found.node).flat_map(|read| match read.input {
            input if to.terminal.is_some() && input != NodeInput::Edge => [None, None],
            // Of several inputs, an entry without one names the one without a name.
            input if to.terminal.is_none() && found.unnamed == 1 && self.without_a_name(found.node, input).is_none() => [None, None],
            NodeInput::Edge if found.enters.is_some_and(|enters| enters != read.name) => [None, None],
            NodeInput::Edge => [from.node.name, read.name].map(|name| Some(EntryInput::Value(name))),
            NodeInput::Source(name) => [Some(EntryInput::Value(name)), None],
            input => match (self.written(found.node, input), input) {
                (Some(terminal), _) => [Some(EntryInput::Written(terminal)), None],
                (None, NodeInput::Slot(slot)) if self.filled(found.node, input).is_some() => [Some(EntryInput::Unwritten(slot)), None],
                (None, _) => [None, None],
            },
        });
        let mut seen = HashSet::new();
        Some(named.flatten().filter(|input| seen.insert(*input)).take(most).collect())
    }

    /// [`Namesakes::starting_at`], found once for each name.
    fn reached(&mut self, from: &NodeRef) -> Option<Rc<Reached>> {
        let start = (from.name, from.is_label);
        if let Some(known) = self.reached.get(&start) {
            return Some(Rc::clone(known));
        }
        let found = Rc::new(self.starting_at(from)?);
        self.reached.insert(start, Rc::clone(&found));
        Some(found)
    }

    /// Where the wires that `from` names go; none past the budget.
    fn starting_at(&self, from: &NodeRef) -> Option<Reached> {
        let found = self.outputs.found();
        let wires: Vec<usize> = match from.is_label {
            true => found.labels.get(&from.name).map(|(wire, _)| *wire).into_iter().collect(),
            false => found.named.get(&from.name).into_iter().flatten().copied().collect(),
        };
        let pairs: usize = wires.iter().filter_map(|wire| self.readers.get(wire)).map(Vec::len).sum();
        if !self.outputs.spend(wires.len() + pairs) {
            return None;
        }
        let nodes = |wire: usize| self.readers.get(&wire).into_iter().flatten().map(move |at| (wire, *at));
        let mut ends: Vec<(usize, usize)> = wires.into_iter().flat_map(nodes).collect();
        let several = |ends: &[(usize, usize)]| ends.windows(2).any(|pair| matches!(pair, [(_, a), (_, b)] if a != b));
        // The judge is asked about the units only when they can matter.
        if several(&ends) {
            // For `unnamed_inputs` and `named_inputs` too, which read them once more each.
            if !self.outputs.spend(self.reads_at(&ends)) {
                return None;
            }
            ends.retain(|(wire, at)| self.values(*wire, *at).next().is_some());
        }
        let alone = ends.first().filter(|_| !several(&ends)).map(|(_, at)| *at);
        Some(Reached { alone, ends, unnamed: OnceCell::new(), all: OnceCell::new(), inputs: OnceCell::new() })
    }

    /// How many reads a walk of `ends` passes.
    fn reads_at(&self, ends: &[(usize, usize)]) -> usize {
        ends.iter().map(|(wire, at)| self.reads_of(*wire, *at).len()).sum()
    }

    /// How the node `at` reads `wire`.
    fn reads_of(&self, wire: usize, at: usize) -> &[WireRead<'_>] {
        self.reads.get(at).and_then(|node| node.wires.get(&wire)).map(|wire| wire.reads.as_slice()).unwrap_or_default()
    }

    /// [`Namesakes::reads_of`], a unit, a category or an element of its name left out.
    fn values(&self, wire: usize, at: usize) -> impl Iterator<Item = &WireRead<'_>> {
        self.reads_of(wire, at).iter().filter(move |read| self.outputs.is_value(read))
    }

    /// The node that holds all the others among `ends`.
    fn around(&self, ends: &[(usize, usize)]) -> Option<usize> {
        if !self.outputs.spend(ends.len()) {
            return None;
        }
        let outer = ends.iter().map(|(_, at)| *at).min()?;
        let node = self.nodes.get(outer)?;
        ends.iter().all(|(_, at)| self.nodes.get(*at).is_some_and(|other| inside(other, node))).then_some(outer)
    }

    fn unnamed_inputs(&self, ends: &[(usize, usize)]) -> Matches {
        let mut found = Matches::default();
        for &(wire, at) in ends {
            let inputs: HashSet<NodeInput> = self.values(wire, at).filter_map(|read| self.without_a_name(at, read.input)).collect();
            found.add(inputs.len(), at, wire);
        }
        found
    }

    /// Every input that these wires reach, as `check` counts them for an entry that names none: the values of one variadic parameter, like
    /// the places without a name, count as one (spec 11).
    fn all_inputs(&self, ends: &[(usize, usize)]) -> Matches {
        let mut found = Matches::default();
        for &(wire, at) in ends {
            let input = |read: &WireRead<'_>| match (self.without_a_name(at, read.input), self.filled(at, read.input)) {
                (Some(unnamed), _) => (Some(unnamed), None, None),
                (None, Some(Filled::Parameter(param) | Filled::Value(param, _))) => (None, Some(param), None),
                (None, _) => (Some(read.input), None, read.enters()),
            };
            let inputs: HashSet<(Option<NodeInput>, Option<Parameter>, Option<Name>)> = self.values(wire, at).map(input).collect();
            // Of one input alone, the name that enters by it tells its wire.
            let enters = inputs.iter().find_map(|(_, _, enters)| *enters);
            found.add_all(Matches { count: inputs.len(), node: at, wire, enters });
        }
        found
    }

    /// `input` if it has no name. The places of the elements of an array, or of the values of a variant, count as one (spec 11).
    fn without_a_name(&self, at: usize, input: NodeInput) -> Option<NodeInput> {
        match input {
            NodeInput::Nameless | NodeInput::Unnamed(_) | NodeInput::Slot(Slot::Value | Slot::Element(_)) => Some(input.unplaced()),
            NodeInput::Slot(Slot::Arg(_)) => matches!(self.filled(at, input), Some(Filled::Place(_))).then_some(NodeInput::Slot(Slot::Arg(0))),
            NodeInput::Slot(_) | NodeInput::After | NodeInput::Source(_) | NodeInput::Next(_) | NodeInput::Edge => None,
        }
    }

    /// None past the budget.
    fn at_input(&self, reached: &Reached, terminal: Terminal) -> Option<Matches> {
        let inputs = reached.inputs.get_or_init(|| self.named_inputs(&reached.ends));
        let mut found = inputs.by_terminal.get(&terminal).copied().unwrap_or_default();
        if let Some(wires) = terminal.name().and_then(|name| self.outputs.found().named.get(&name)) {
            // Through the shorter list, as in `OutputWires::ends_at`, and once for each entry.
            if !self.outputs.spend(wires.len().min(inputs.crossed.len())) {
                return None;
            }
            let crossed: Vec<&Crossed> = if wires.len() < inputs.crossed.len() {
                wires.iter().filter_map(|wire| inputs.crossed.get(wire)).collect()
            } else {
                inputs.crossed.iter().filter(|(wire, _)| wires.contains(wire)).map(|(_, crossed)| crossed).collect()
            };
            let own = terminal.name();
            crossed.iter().filter_map(|crossed| crossed.by_name.get(&own?)).for_each(|matches| found.add_all(*matches));
            // As `check` reads it, a name that enters by no wire is another name of those that do.
            if found.count == 0 {
                crossed.iter().for_each(|crossed| found.add_all(crossed.all));
            }
        }
        Some(found)
    }

    fn named_inputs(&self, ends: &[(usize, usize)]) -> NamedInputs {
        let mut found = NamedInputs::default();
        for &(wire, at) in ends {
            let mut terminals: HashSet<Terminal> = HashSet::new();
            let mut entering: HashSet<Name> = HashSet::new();
            for read in self.values(wire, at) {
                entering.extend(read.enters());
                let Some(terminal) = self.written(at, read.input) else { continue };
                // The parameter alone names a value of a variadic one too.
                terminals.extend(terminal.param().map(Terminal::Name));
                terminals.insert(terminal);
            }
            for terminal in terminals {
                found.by_terminal.entry(terminal).or_default().add(1, at, wire);
            }
            for name in entering {
                let crossed = found.crossed.entry(wire).or_default();
                let matches = Matches { count: 1, node: at, wire, enters: Some(name) };
                crossed.by_name.entry(name).or_default().add_all(matches);
                crossed.all.add_all(matches);
            }
        }
        found
    }

    /// What the input `input` of the node `at` is among those of its callee. None for an input that is no argument, for an `after:`, for an
    /// argument past the last parameter, and for one by position to an unknown callee.
    fn filled(&self, at: usize, input: NodeInput) -> Option<Filled<Parameter>> {
        let line = self.lines.get(at).copied().flatten()?;
        match input {
            NodeInput::Slot(Slot::Arg(index)) => self.outputs.arguments(line).get(index)?.input,
            _ => None,
        }
    }

    /// The input `input` of the node `at`, as an entry writes it after the node. None also for an input whose name the file does not hold: no
    /// entry names it.
    fn written(&self, at: usize, input: NodeInput) -> Option<Terminal> {
        let names = &self.outputs.edit.names;
        // As `Terminal::place_of` holds a place past a `u32`.
        let numbered = |place: usize| u32::try_from(place).unwrap_or(u32::MAX);
        match input {
            NodeInput::Slot(Slot::Arg(_)) => match self.filled(at, input)? {
                Filled::Place(place) => Some(Terminal::Place(numbered(place))),
                Filled::Parameter(Parameter::Named(name)) => Some(Terminal::Name(name)),
                Filled::Value(Parameter::Named(param), place) => Some(Terminal::Value { param, place: numbered(place) }),
                Filled::Parameter(Parameter::Unwritten(_)) | Filled::Value(Parameter::Unwritten(_), _) => None,
            },
            NodeInput::Slot(slot) => {
                let line = self.lines.get(at).copied().flatten()?;
                let text = input_name(self.outputs.edit, self.outputs.judge, line, slot)?;
                Terminal::place_of(&text).map(Terminal::Place).or_else(|| names.find(&text).map(Terminal::Name))
            }
            NodeInput::After => names.find("after").map(Terminal::Name),
            NodeInput::Source(name) | NodeInput::Next(name) => Some(Terminal::Name(name)),
            NodeInput::Unnamed(None) => Some(Terminal::Place(0)),
            NodeInput::Nameless | NodeInput::Unnamed(Some(_)) | NodeInput::Edge => None,
        }
    }
}

impl Found {
    fn of(edit: &Edit, function: &Function, outputs: &HashSet<Name>, notches: &[(NodeRef, Name)]) -> Found {
        let bindings = Bindings::of(scope::values(function));
        let wires = bindings.wires(function);
        let mut named: HashMap<Name, HashSet<usize>> = HashMap::new();
        let mut given: HashMap<Name, Given> = HashMap::new();
        for (id, value) in bindings.values.iter().enumerate() {
            named.entry(value.name).or_default().extend(wires.get(&id));
            let Bound::Line(loc, _) = &value.bound else { continue };
            if !loc.body.is_empty() || !outputs.contains(&value.name) || given.contains_key(&value.name) {
                continue;
            }
            let (sources, array) = Sources::of_an_output(function, loc, id, &bindings, &wires);
            given.insert(value.name, Given { line: loc.clone(), value: id, sources, array });
        }
        let depths = scope::labels(function).into_iter().map(|(label, loc)| (label, loc.body.len()));
        let labels = (bindings.values.len()..).zip(depths).map(|(wire, (label, depth))| (label, (wire, depth))).collect();
        let mut entered: HashMap<Id, HashSet<Name>> = HashMap::new();
        if !notches.is_empty() {
            let nodes = entry_index(function, &index(function));
            for (node, value) in notches {
                let statement = named_by(&nodes, node).and_then(|loc| scope::statement(function, loc));
                if let Some(statement) = statement.filter(|statement| !scope::subs(statement).is_empty()) {
                    entered.entry(statement.id).or_default().insert(*value);
                }
            }
        }
        Found { bindings, wires, named, given, elements: elements(edit, function), labels, entered }
    }

    /// What `node` reads, in one walk of its line and of what it holds. `wires`: the wires of the values, as [`Bindings::wires`] gives them.
    fn node_reads<'f>(&self, edit: &Edit, node: &Loc, line: &'f Statement, wires: &HashMap<usize, usize>) -> NodeReads<'f> {
        let mut found = NodeReads::default();
        let mut pending: Vec<(Loc, &'f Statement)> = vec![(node.clone(), line)];
        let depth = node.body.len();
        while let Some((loc, statement)) = pending.pop() {
            for (sub, (body, _)) in scope::subs(statement).into_iter().enumerate() {
                let path = loc.sub(sub);
                pending.extend(body.statements.iter().enumerate().map(|(index, inner)| (Loc { body: path.clone(), index }, inner)));
            }
            // By the last step of its body alone: `names_read` copies the path for each name, which would cost the depth of the body. A longer
            // `seen_in` is the body of an arm, for a name of its `yield`: the whole path is made for those names alone.
            let near = Loc { body: loc.body.last().copied().into_iter().collect(), index: loc.index };
            for read in names_read(edit, statement, &near) {
                let arm = read.seen_in.get(near.body.len()).map(|step| loc.sub(step.sub));
                let seen_in = arm.as_deref().unwrap_or(&loc.body);
                let Some(id) = self.bindings.read(read.name, seen_in) else { continue };
                let (Some(value), Some(wire)) = (self.bindings.values.get(id), wires.get(&id)) else { continue };
                // Inside, only the ends of a body reach the node itself; a value from outside crosses its edge to any reader.
                let gives = read.at_holder || matches!(read.input, NodeInput::Next(_));
                let at_node = loc.body.len() == depth || (gives && loc.body.len() == depth + 1);
                let crosses = seen_in.len() > depth && value.seen_in.len() <= depth;
                let inputs = [at_node.then_some(read.input), crosses.then_some(NodeInput::Edge)];
                let asked = match read.input {
                    NodeInput::Slot(slot @ Slot::Arg(index)) if operand(statement, slot).is_some_and(|held| self.can_be_no_value(held)) => {
                        Some((statement, index))
                    }
                    _ => None,
                };
                for input in inputs.into_iter().flatten() {
                    found.names.insert(read.name);
                    found.wires.entry(*wire).or_default().reads.push(WireRead { name: read.name, input, asked });
                }
            }
            for &name in self.entered.get(&statement.id).into_iter().flatten() {
                let Some(id) = self.bindings.read(name, &loc.body) else { continue };
                let (Some(value), Some(wire)) = (self.bindings.values.get(id), wires.get(&id)) else { continue };
                if value.seen_in.len() <= depth {
                    found.names.insert(name);
                    found.wires.entry(*wire).or_default().reads.push(WireRead { name, input: NodeInput::Edge, asked: None });
                }
            }
            for (label, input) in labels_read(statement) {
                let Some(&(wire, home)) = self.labels.get(&label) else { continue };
                let at_node = loc.body.len() == depth || (matches!(input, NodeInput::Next(_)) && loc.body.len() == depth + 1);
                // An input of a structure bears the name of the value that crosses its edge, and a label gives it none (spec 11).
                let crosses = loc.body.len() > depth && home <= depth;
                for input in [at_node.then_some(input), crosses.then_some(NodeInput::Nameless)].into_iter().flatten() {
                    found.wires.entry(wire).or_default().reads.push(WireRead { name: label, input, asked: None });
                }
            }
        }
        found
    }

    /// Whether an argument that reads the name of a value can be a unit (`[z]`), an error category (`z.w`) or an element (R-1, R-5).
    fn can_be_no_value(&self, argument: &Operand) -> bool {
        match argument {
            Operand::Bracket(..) => true,
            Operand::Path(path) => !path.rest.is_empty() || self.elements.contains(&path.first),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use labcraft_types::Interner;

    use super::*;

    /// Spec R-2 and R-3: a name reads the value of the innermost body around the reader that binds it, the first one when that body binds
    /// the name twice. A body beside the reader is not around it, whatever the order of the two.
    #[test]
    fn a_name_reads_the_innermost_body_around_the_reader() {
        let mut names = Interner::new();
        let (x, k, z) = (names.intern("x"), names.intern("k"), names.intern("z"));
        let value = |name, seen_in: &[Step]| Value { name, bound: Bound::Input, seen_in: seen_in.to_vec() };
        let step = |stmt, sub| Step { stmt, sub };
        let (first, second) = (step(1, 0), step(1, 1));
        let of_x = [value(x, &[]), value(x, &[]), value(x, &[second, step(0, 0)]), value(x, &[second])];
        let others = [value(k, &[]), value(k, &[first]), value(z, &[first])];
        let bindings = Bindings::of(of_x.into_iter().chain(others).collect());
        for (name, frame, read) in [
            (x, &[][..], Some(0)),
            (x, &[first], Some(0)),
            (x, &[second], Some(3)),
            (x, &[second, step(0, 0)], Some(2)),
            (x, &[second, step(2, 0)], Some(3)),
            (k, &[first, step(2, 0)], Some(5)),
            (k, &[second, step(2, 0)], Some(4)),
            (z, &[second, step(2, 0)], None),
            (z, &[], None),
        ] {
            assert_eq!(bindings.read(name, frame), read, "{frame:?}");
        }
    }
}
