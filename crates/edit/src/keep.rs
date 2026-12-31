//! Each wire keeps its route (commands.md 9.1). An entry of `layout` without an input names the only wire of its value to its
//! node, or of several the one that reaches an input without a name (spec 11): a command that draws or removes another wire of
//! that value to that node changes what the entry names, though it did not touch it. So after every command, whichever it is,
//! each entry that was there before names the wire that it named, by its input when it must, or goes with that wire.

mod reads;

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use labcraft_format::canonical_orders;
use labcraft_graph::{Attached, Function, Id, LayoutItem, LayoutKind, Rhs, Statement, StatementKind, Terminal, TerminalRef};
use labcraft_types::{Limits, Name};

use crate::bindings::Bindings;
use crate::delete::sources;
use crate::fragment::{self, Index, named_by};
use crate::model::Edit;
use crate::places::{Slot, operand};
use crate::refs::{NodeName, entry_of};
use crate::route::{Texts, follow, parts, texts_of};
use crate::scope::{self, BodyPath, Bound, Loc, Step};
use crate::{EditError, Judge, Renamed, WireDrawn};

/// An entry that names more wires than this, the places of one value in an array, is left as it is *(proposed)*: each would
/// take an entry of its own.
pub(crate) const MOST_NAMED: usize = 64;

/// The points that one command copies at most, when an entry becomes one for each of the places that it names, as many as the
/// drawing gives to such places. An entry that would copy more stays whole.
const MOST_COPIED: usize = 100_000;

/// Whether an entry of `points` points can become `entries` of them, all but the first a copy. `copied`: the points that the command copied
/// before, and then these too ([`Edit::points_copied`]).
pub(crate) fn copies(copied: &mut usize, points: usize, entries: usize) -> bool {
    // An entry without a point still takes a line.
    let total = copied.saturating_add(points.max(1).saturating_mul(entries.saturating_sub(1)));
    let fits = total <= MOST_COPIED;
    if fits {
        *copied = total;
    }
    fits
}

/// What a wire reaches of the node that an entry names, or the input that the entry writes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Input {
    /// The selector of a `match` or a `handle`, which an entry writes as the place 0 (commands.md 9.2).
    Selector,
    /// The duration of the `timeout` of an `events`, which no entry names by an input (spec 11, 6.5).
    Duration,
    /// From inside a structure, its `until`, a `collect`, a `last` or a `yield`, or from the node to the output of its name: no entry can name
    /// one of several.
    Inside,
    /// An element of an array or a value of a variant, by its place; a value of a variadic parameter, by its place in it.
    Place(Option<String>, u32),
    /// A parameter, a field, a carry, a clause, the source of an arm or `after`.
    Named(String),
    /// Where a value from outside crosses the edge of a structure, by the name that enters: each name of a value has a wire of its own there
    /// (spec 11).
    Crossing(String),
}

impl Input {
    /// From its text after the node: `b`, `1`, `errs.1`.
    fn read(text: &str) -> Input {
        let (param, piece) = text.rsplit_once('.').map_or((None, text), |(param, piece)| (Some(param.to_owned()), piece));
        Terminal::place_of(piece).map_or_else(|| Input::Named(text.to_owned()), |place| Input::Place(param, place))
    }

    /// Its text in an entry that names it; none for one that no entry names by an input, and for the edge, which has the names of a value.
    fn written(&self) -> Option<String> {
        match self {
            Input::Selector => Some("0".to_owned()),
            Input::Duration | Input::Inside | Input::Crossing(_) => None,
            Input::Place(Some(param), place) => Some(format!("{param}.{place}")),
            Input::Place(None, place) => Some(place.to_string()),
            Input::Named(name) => Some(name.clone()),
        }
    }
}

/// Where a wire that an entry named is, once the command is done.
enum Now {
    /// At this input; `true` for one that went from the header of its structure to a notch, or back.
    At(usize, bool),
    /// Removed, or one that no entry can name any more (spec 11: a `yield` of two arms).
    Gone,
    /// The node has a new input that may be it, renamed or moved: the entry is as the command left it.
    Unsure,
}

/// The inputs of a node that the wires of one name reach, one per wire drawn.
#[derive(Default)]
struct Inputs {
    list: Vec<Input>,
    /// The wire that reaches each of `list`, none for one whose start names no value.
    wires: Vec<Option<usize>>,
    /// The value that each of `wires` starts at.
    origins: Vec<Option<Origin>>,
    /// The places in `list` of those that an entry names by each input that it can write: a value of a variadic parameter by
    /// its place in it, and by the parameter alone. The edge of a structure is there as itself.
    written: HashMap<Input, Vec<usize>>,
    /// The places in `list` where each wire crosses the edge of a structure, one for each of its names that enters.
    crossing: BTreeMap<usize, Vec<usize>>,
    /// What an entry without an input names.
    alone: Vec<usize>,
}

/// An entry of a node that the command changed.
struct Entry {
    id: Id,
    /// The value where it starts, before the command and now.
    value: (String, String),
    /// Its input as the file writes it now.
    written: Option<Input>,
    /// How many points its route has.
    points: usize,
    node: Rc<Loc>,
    /// What its value reached before the command.
    reached: Rc<Inputs>,
    /// The wires that it named, among these.
    named: Rc<[usize]>,
    /// Whether the node whose input the command replaced reads the value no more; none for another node.
    lost_endpoint: Option<bool>,
    lost_read: bool,
}

/// The entries from one value, by whatever names, to one node that the command changed.
struct Ends<'e> {
    /// Whether the node is a structure, whose inputs bear the names of values.
    structure: bool,
    /// What the value reached before the command, and what it reaches now.
    reached: Rc<Inputs>,
    now: Rc<Inputs>,
    entries: Vec<&'e Entry>,
}

/// The `wire` entries of a file, each by its id, with the number of its points.
fn entries(edit: &Edit) -> impl Iterator<Item = (Id, &TerminalRef, &TerminalRef, usize)> {
    edit.file.layout.iter().flat_map(|layout| &layout.items).filter_map(|item| match &item.kind {
        LayoutKind::Wire { from, to, via } => Some((item.id, from, to, via.len())),
        _ => None,
    })
}

fn is_structure(statement: &Statement) -> bool {
    matches!(&statement.kind, StatementKind::Binding { value: Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) | Rhs::For(_) | Rhs::Loop(_), .. })
}

/// The values of a function by their names. A line `x = y` gives the wire of `y` a second name (spec 5.1, 11).
struct Names<'a> {
    edit: &'a Edit,
    bindings: Bindings,
    /// [`Bindings::wires`].
    wires: HashMap<usize, usize>,
    /// The wires of each name, in every body that binds it, as `check` reads the start of an entry.
    named: HashMap<Name, BTreeSet<usize>>,
    /// The names of each wire, in the order of the values.
    names: HashMap<usize, Vec<Name>>,
    /// The wire of each output that has the name of an input too: a read of that name gives the input (R-2).
    outputs: HashMap<Name, usize>,
    /// The value that each wire starts at.
    origins: HashMap<usize, Origin>,
}

/// A value, the same before a command and after it: the id of its input or of its line, the body of the line whose head binds it, and its rank
/// among the values bound there.
type Origin = (Id, Option<usize>, usize);

impl<'a> Names<'a> {
    fn of(edit: &'a Edit, function: &Function) -> Names<'a> {
        let bindings = Bindings::of(scope::values(function));
        let wires = bindings.wires(function);
        let mut named: HashMap<Name, BTreeSet<usize>> = HashMap::new();
        let mut names: HashMap<usize, Vec<Name>> = HashMap::new();
        let mut outputs = HashMap::new();
        let mut origins = HashMap::new();
        // The inputs come first among the values.
        let mut params = function.signature.params.iter().filter(|param| !param.element);
        let inputs: HashSet<Name> = params.clone().map(|param| param.name).collect();
        let mut rank = 0;
        let mut head: Option<(&Loc, usize)> = None;
        for (id, value) in bindings.values.iter().enumerate() {
            let line = |loc: &Loc| scope::statement(function, loc).map(|statement| statement.id);
            let origin = match &value.bound {
                Bound::Input => params.next().map(|param| (param.id, None, 0)),
                Bound::Line(loc, target) => line(loc).map(|line| (line, None, *target)),
                Bound::Head(loc, sub) => {
                    rank = if head == Some((loc, *sub)) { rank + 1 } else { 0 };
                    head = Some((loc, *sub));
                    line(loc).map(|line| (line, Some(*sub), rank))
                }
            };
            let Some(&wire) = wires.get(&id) else { continue };
            named.entry(value.name).or_default().insert(wire);
            names.entry(wire).or_default().push(value.name);
            if matches!(&value.bound, Bound::Line(loc, _) if loc.body.is_empty()) && inputs.contains(&value.name) {
                outputs.insert(value.name, wire);
            }
            if bindings.second_name_of(function, value).is_none() {
                origins.extend(origin.map(|origin| (wire, origin)));
            }
        }
        Names { edit, bindings, wires, named, names, outputs, origins }
    }

    /// The wire that `name` reads in the body `frame` (R-2, R-3).
    fn read(&self, name: &str, frame: &[Step]) -> Option<usize> {
        let id = self.bindings.read(self.edit.names.find(name)?, frame)?;
        self.wires.get(&id).copied()
    }

    fn wires_named(&self, name: &str) -> Option<&BTreeSet<usize>> {
        self.named.get(&self.edit.names.find(name)?)
    }
}

/// The bodies of a function as the drawing numbers them ([`WireDrawn::body`]): each before those inside it, in the canonical order of the lines
/// (spec 5.2). The text has its lines in that order; `function`, as a command leaves it, can have them in another.
fn bodies(edit: &Edit, function: &Function) -> Vec<BodyPath> {
    let orders = canonical_orders(&function.body, &function.signature, &edit.names);
    let mut found = Vec::new();
    let mut pending = vec![(BodyPath::new(), &function.body, orders.of_function())];
    while let Some((path, body, order)) = pending.pop() {
        let lines = match order {
            Some(Ok(order)) => order.to_vec(),
            _ => (0..body.statements.len()).collect(),
        };
        let mut inner = Vec::new();
        for index in lines {
            let Some(statement) = body.statements.get(index) else { continue };
            let StatementKind::Binding { value, .. } = &statement.kind else { continue };
            for (sub, (body, _)) in scope::subs(statement).into_iter().enumerate() {
                let owner = value.arms().get(sub).map_or(statement.id, |arm| arm.id);
                inner.push((Loc { body: path.clone(), index }.sub(sub), body, orders.of(owner)));
            }
        }
        found.push(path);
        pending.extend(inner.into_iter().rev());
    }
    found
}

/// What tells apart the inputs of a node by the names that the drawing gives them.
struct Header {
    structure: bool,
    selector: bool,
    events: bool,
    /// The names that the clauses of a loop, or the sources of the arms of an `events`, give to inputs of their own.
    names: HashSet<Name>,
}

impl Header {
    fn of(function: &Function, loc: &Loc) -> Header {
        let statement = scope::statement(function, loc);
        let value = statement.and_then(|statement| match &statement.kind {
            StatementKind::Binding { value, .. } => Some((statement, value)),
            _ => None,
        });
        let names = match value {
            Some((statement, Rhs::For(_) | Rhs::Loop(_))) => scope::head_names(statement, 0).into_iter().collect(),
            Some((statement, Rhs::Events(_))) => sources(statement).into_iter().map(|(_, name)| name).collect(),
            _ => HashSet::new(),
        };
        Header {
            structure: statement.is_some_and(is_structure),
            selector: statement.is_some_and(|statement| operand(statement, Slot::Selector).is_some()),
            events: matches!(value, Some((_, Rhs::Events(_)))),
            names,
        }
    }

    /// The input that a wire reaches, drawn as `value -> node.input`; `outside`: in the body that holds the node, not in one of its own.
    fn input(&self, edit: &Edit, value: &str, input: Option<&str>, outside: bool) -> Input {
        // The selector is drawn `n -> m`, or `n -> m.0` when `m` is also an output of the function (commands.md 9.2).
        let Some(input) = input.filter(|input| !(self.selector && *input == "0")) else {
            return if self.selector && outside { Input::Selector } else { Input::Inside };
        };
        // `h.timeout` is the duration, unless the value is named `timeout`: a notifier, or one that crosses the edge.
        if self.events && input == "timeout" && value != "timeout" {
            return Input::Duration;
        }
        if outside && self.is_entered_by(edit, value, input) { Input::Crossing(input.to_owned()) } else { Input::read(input) }
    }

    /// Whether a value of the frame around enters the structure by `input`, which is then the name that enters, `j` in `k -> y.j` for `j = k`, or
    /// the path of a field, as in `step -> m.step.low`.
    fn is_entered_by(&self, edit: &Edit, value: &str, input: &str) -> bool {
        let of_a_field = input.strip_prefix(value).is_some_and(|rest| rest.starts_with('.'));
        let of_the_header = || edit.names.find(input).is_some_and(|name| self.names.contains(&name));
        self.structure && (of_a_field || labcraft_format::is_name(input)) && !of_the_header()
    }
}

/// Which wires drawn enter a structure from the frame around it, by their value, their node and their input ([`Header::is_entered_by`]).
#[derive(Default)]
pub(crate) struct Entered(HashMap<Loc, Header>);

impl Entered {
    pub fn is_entered(&mut self, edit: &Edit, function: &Function, loc: &Loc, (value, input): (&str, &str)) -> bool {
        let header = self.0.entry(loc.clone()).or_insert_with(|| Header::of(function, loc));
        header.is_entered_by(edit, value, input) && !(header.events && input == "timeout" && value != "timeout")
    }
}

/// Where a wire drawn starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Start<'a> {
    /// At a value, by its wire ([`Bindings::wires`]): each name of the value starts it.
    Wire(usize),
    /// At a label, or at a name that its body does not bind, in a file under repair.
    Text(&'a str),
}

/// The wires drawn to each of the nodes asked about.
struct Reached<'a> {
    names: Names<'a>,
    nodes: HashMap<&'a Loc, HashMap<Start<'a>, Vec<Input>>>,
    /// What [`Reached::inputs`] found, once for all the names of one wire.
    known: HashMap<(&'a Loc, Vec<Start<'a>>), Rc<Inputs>>,
}

impl<'a> Reached<'a> {
    /// `asked`: the nodes asked about.
    fn new(edit: &'a Edit, judge: &dyn Judge, function: &Function, index: &'a Index, drawn: &'a [WireDrawn], asked: &HashSet<&Loc>) -> Reached<'a> {
        let names = Names::of(edit, function);
        let bodies = bodies(edit, function);
        let crossings = reads::crossings(edit, judge, function, (&names.bindings, &names.wires), asked);
        let mut headers: HashMap<&Loc, Header> = HashMap::new();
        let mut nodes: HashMap<&Loc, HashMap<Start, Vec<Input>>> = HashMap::new();
        // A second name of a value that reaches an input which a wire of the value reaches already in that body is the same wire (spec 11). One
        // name drawn twice there, for the two bounds of a range or twice in one `yield`, is two: no entry can name one of them.
        let mut times: HashMap<(&Loc, Start, usize, Input, &str), usize> = HashMap::new();
        let mut counted: HashSet<(&Loc, Start, usize, Input, usize)> = HashSet::new();
        for wire in drawn {
            let Some((value, node, input)) = parts(&wire.name) else { continue };
            let node = NodeName::parse(node);
            let found = edit.names.find(&node.text).and_then(|name| index.get(&(node.is_label, name))).map(Vec::as_slice);
            let Some([loc]) = found else { continue };
            if !asked.contains(loc) {
                continue;
            }
            let body = bodies.get(wire.body);
            let header = headers.entry(loc).or_insert_with(|| Header::of(function, loc));
            // From a node to the output of its name: it reaches no input of the node, not even the selector.
            let to_its_output = input.is_none() && !node.is_label && node.text == value && body.is_some_and(Vec::is_empty);
            let reached = header.input(edit, value, input, body == Some(&loc.body) && !to_its_output);
            let output = || names.outputs.get(&edit.names.find(value).filter(|_| to_its_output)?).copied();
            let read = output().or_else(|| names.read(value, body?)).map_or(Start::Text(value), Start::Wire);
            // In the frame around the structure, another value can have the name of the start (R-3), but not the name that enters.
            let starts: Vec<(Start, Input)> = match &reached {
                Input::Crossing(input) => match crossings.get(loc).and_then(|fields| fields.get(input)) {
                    Some(fields) => fields.iter().map(|(wire, name)| (Start::Wire(*wire), Input::Crossing(edit.text(*name).to_owned()))).collect(),
                    None => vec![(body.and_then(|body| names.read(input, body)).map_or(read, Start::Wire), reached)],
                },
                _ => vec![(read, reached)],
            };
            for (start, reached) in starts {
                let (reached, time) = match (reached, start) {
                    (Input::Crossing(name), Start::Wire(_)) => (Input::Crossing(name), 1),
                    (reached, _) => {
                        let reached = if matches!(reached, Input::Crossing(_)) { Input::Named(value.to_owned()) } else { reached };
                        let time = times.entry((loc, start, wire.body, reached.clone(), value)).or_insert(0);
                        *time += 1;
                        (reached, *time)
                    }
                };
                if counted.insert((loc, start, wire.body, reached.clone(), time)) {
                    nodes.entry(loc).or_default().entry(start).or_default().push(reached);
                }
            }
        }
        Reached { names, nodes, known: HashMap::new() }
    }

    /// The inputs of the node at `loc` that the wires named `value` reach.
    fn inputs(&mut self, value: &'a str, loc: &'a Loc) -> Rc<Inputs> {
        let node = self.nodes.get(loc);
        let mut starts: Vec<Start<'a>> = Vec::new();
        if let Some(node) = node {
            // Through the shorter list: many bodies can bind a name, and many values can reach a node.
            match self.names.wires_named(value) {
                Some(named) if named.len() < node.len() => {
                    starts.extend(named.iter().map(|wire| Start::Wire(*wire)).filter(|start| node.contains_key(start)));
                }
                Some(named) => starts.extend(node.keys().filter(|start| matches!(start, Start::Wire(wire) if named.contains(wire)))),
                None => {}
            }
            starts.extend(Some(Start::Text(value)).filter(|start| node.contains_key(start)));
        }
        starts.sort_unstable();
        let made = |(_, starts): &(&Loc, Vec<Start>)| Rc::new(node.map_or_else(Inputs::default, |node| Inputs::of(node, starts, &self.names)));
        Rc::clone(self.known.entry((loc, starts)).or_insert_with_key(made))
    }
}

/// The places of the inputs that `fits` takes.
fn places(inputs: &[Input], fits: impl Fn(&Input) -> bool) -> Vec<usize> {
    inputs.iter().enumerate().filter(|(_, input)| fits(input)).map(|(at, _)| at).collect()
}

impl Inputs {
    /// Those that the wires `starts` reach, among the wires of a node.
    fn of(node: &HashMap<Start, Vec<Input>>, starts: &[Start], names: &Names) -> Inputs {
        // Of several wires of one name, an entry never names the places of one as one: a few tell that. Many names can each share a wire of
        // many places.
        let most = if starts.len() > 1 { MOST_NAMED + 1 } else { usize::MAX };
        let mut found = Inputs::default();
        for start in starts {
            let wire = match start {
                Start::Wire(wire) => Some(*wire),
                Start::Text(_) => None,
            };
            for input in node.get(start).into_iter().flatten().take(most) {
                found.add(wire, input);
                found.origins.push(wire.and_then(|wire| names.origins.get(&wire).copied()));
            }
        }
        let all: Vec<usize> = (0..found.list.len()).collect();
        found.alone = if found.are_one(&all) {
            all
        } else {
            // With several wires, the one that reaches an input without a name.
            let unnamed = places(&found.list, |input| !matches!(input, Input::Named(_) | Input::Crossing(_) | Input::Place(Some(_), _)));
            if found.are_one(&unnamed) { unnamed } else { Vec::new() }
        };
        found
    }

    fn add(&mut self, wire: Option<usize>, input: &Input) {
        let at = self.list.len();
        let mut write = |input: Input| self.written.entry(input).or_default().push(at);
        match input {
            Input::Selector => write(Input::Place(None, 0)),
            Input::Duration | Input::Inside => {}
            Input::Place(None, _) | Input::Named(_) => write(input.clone()),
            Input::Place(Some(param), _) => {
                write(input.clone());
                write(Input::Named(param.clone()));
            }
            Input::Crossing(_) => {
                write(input.clone());
                if let Some(wire) = wire {
                    self.crossing.entry(wire).or_default().push(at);
                }
            }
        }
        self.list.push(input.clone());
        self.wires.push(wire);
    }

    /// Whether these count as one wire for an entry (spec 11): one alone, or one value in several places of one array or of one parameter.
    fn are_one(&self, found: &[usize]) -> bool {
        let place = |at: &usize| match (self.list.get(*at), self.wires.get(*at)) {
            (Some(Input::Place(param, _)), Some(wire)) => Some((param, wire)),
            _ => None,
        };
        match found {
            [] => false,
            [_] => true,
            [first, others @ ..] => place(first).is_some_and(|first| others.iter().all(|other| place(other) == Some(first))),
        }
    }

    /// Those that reach the input `written`. At the edge of a structure, a name that does not enter is another name of those of its value that do.
    fn at(&self, written: &Input, names: &Names) -> Cow<'_, [usize]> {
        let exact = self.written.get(written).map_or(&[][..], Vec::as_slice);
        let Input::Named(name) = written else { return Cow::Borrowed(exact) };
        if self.crossing.is_empty() {
            return Cow::Borrowed(exact);
        }
        let own = self.written.get(&Input::Crossing(name.clone())).map_or(&[][..], Vec::as_slice);
        if !exact.is_empty() || !own.is_empty() {
            return Cow::Owned([exact, own].concat());
        }
        let Some(named) = names.wires_named(name) else { return Cow::Borrowed(exact) };
        Cow::Owned(if named.len() < self.crossing.len() {
            named.iter().filter_map(|wire| self.crossing.get(wire)).flatten().copied().collect()
        } else {
            self.crossing.iter().filter(|(wire, _)| named.contains(wire)).flat_map(|(_, at)| at).copied().collect()
        })
    }

    /// The wires that an entry with the input `written` names, read as spec 11 reads it: several only when they count as one.
    fn named(&self, written: Option<&Input>, names: &Names) -> Cow<'_, [usize]> {
        let Some(written) = written else { return Cow::Borrowed(&self.alone) };
        let found = self.at(written, names);
        if self.are_one(&found) { found } else { Cow::Borrowed(&[]) }
    }

    /// Those that are `wanted`: none, one, or several that no entry tells apart.
    fn find(&self, wanted: &Input, names: &Names) -> Cow<'_, [usize]> {
        match wanted {
            Input::Place(..) | Input::Named(_) => match self.written.get(wanted) {
                Some(found) => Cow::Borrowed(found),
                // A carry of the name of its initial value that goes leaves the value to cross the edge by that name.
                None => self.at(wanted, names),
            },
            Input::Crossing(_) => Cow::Borrowed(self.written.get(wanted).map_or(&[][..], Vec::as_slice)),
            Input::Selector | Input::Duration | Input::Inside => Cow::Owned(places(&self.list, |input| input == wanted)),
        }
    }

    /// The input by which an entry from `value` names the wire `at` alone, left out when it can be and `short`, or to the selector; none when
    /// no entry can. The edge of a structure is named by `value`, or by another name of that value when a clause has the name `value`.
    fn input_of(&self, at: usize, short: bool, value: &str, names: &Names) -> Option<Option<String>> {
        let input = self.list.get(at)?;
        let fits = |written: Option<&str>| *self.named(written.map(Input::read).as_ref(), names) == [at];
        let left_out = || fits(None).then_some(None);
        let own = || match input {
            Input::Crossing(_) => {
                let of_the_wire = self.wires.get(at).copied().flatten().and_then(|wire| names.names.get(&wire));
                let others = of_the_wire.into_iter().flatten().map(|name| names.edit.text(*name));
                std::iter::once(value).chain(others).find(|name| fits(Some(name))).map(|name| Some(name.to_owned()))
            }
            input => input.written().filter(|written| fits(Some(written))).map(Some),
        };
        if short || *input == Input::Selector { left_out().or_else(own) } else { own().or_else(left_out) }
    }
}

impl Ends<'_> {
    /// The input `input` as the command renamed it. The source of an arm has the name of a value, and a carry one of its own; a parameter or a
    /// field bears no name of a value, whatever the two are called.
    fn renamed(&self, input: &Input, renamed: &HashMap<&str, &str>) -> Input {
        match input {
            Input::Named(name) if self.structure && !self.now.written.contains_key(input) => {
                Input::Named((*renamed.get(name.as_str()).unwrap_or(&name.as_str())).to_owned())
            }
            Input::Crossing(name) if !self.now.written.contains_key(input) => {
                Input::Crossing((*renamed.get(name.as_str()).unwrap_or(&name.as_str())).to_owned())
            }
            other => other.clone(),
        }
    }

    /// Where the wire that reached `was`, and started at `origin`, is among those that its value reaches now; `new`, those that it did not reach
    /// before.
    fn follow(&self, was: &Input, origin: Option<Origin>, new: &[&Input], names: &Names) -> Now {
        let mut found = self.now.find(was, names);
        // A value that enters by another name than before, and by no more names, keeps its wire.
        if found.is_empty() && matches!(was, Input::Crossing(_)) {
            let is_new = |at: &usize| self.now.list.get(*at).is_some_and(|input| new.contains(&input));
            let crossing = self.now.crossing.values().flatten().filter(|at| is_new(at) && self.now.origins.get(**at) == Some(&origin));
            found = Cow::Owned(crossing.copied().collect());
        }
        // Several values of one name can cross the edge of a structure (R-2, R-3): the wire is the one of the same value.
        let mut own = found.iter().filter(|at| origin.is_some() && self.now.origins.get(**at) == Some(&origin));
        match (own.next(), own.next(), &*found) {
            (Some(&one), None, _) | (_, _, &[one]) => return Now::At(one, false),
            (_, _, []) => {}
            _ => return Now::Gone,
        }
        // A carry given up for its initial value leaves that value to cross the edge of the loop, by a name of its own.
        let crosses_now = |at: &usize| {
            let input = self.now.list.get(*at).filter(|input| matches!(input, Input::Crossing(_)));
            input.is_some_and(|input| !self.reached.written.contains_key(input)) && self.now.origins.get(*at) == Some(&origin)
        };
        if matches!(was, Input::Named(_))
            && origin.is_some()
            && let Some(at) = (0..self.now.list.len()).find(crosses_now)
        {
            return Now::At(at, true);
        }
        // The selector serves as the notch of its value, one wire outside for both (spec 11), and so does the duration of a
        // `timeout`: a value that becomes one of them, or that is it no more, keeps that wire.
        let header = |input: &Input| matches!(input, Input::Selector | Input::Duration);
        let other = match was {
            was if header(was) => places(&self.now.list, |input| matches!(input, Input::Crossing(_))),
            Input::Crossing(_) => places(&self.now.list, header),
            _ => Vec::new(),
        };
        if let [one] = other.as_slice() {
            return Now::At(*one, true);
        }
        let may_be = new.iter().any(|input| match (was, input) {
            (Input::Place(param, _), Input::Place(other, _)) => param == other,
            (Input::Named(_) | Input::Crossing(_), Input::Named(_)) => true,
            _ => false,
        });
        if may_be { Now::Unsure } else { Now::Gone }
    }

    /// The wires that `entry` must name now, and whether one of them went from the header of its structure to a notch, or back. None for an
    /// entry that stays as it is.
    fn wanted(&self, entry: &Entry, reached: &[Input], new: &[&Input], names: &Names) -> Option<(Vec<usize>, bool)> {
        if entry.named.is_empty() || entry.named.len() > MOST_NAMED {
            return None;
        }
        let (mut wires, mut moved) = (Vec::new(), false);
        for (at, was) in entry.named.iter().filter_map(|&at| Some((at, reached.get(at)?))) {
            match self.follow(was, self.reached.origins.get(at).copied().flatten(), new, names) {
                Now::At(at, other) => {
                    wires.push(at);
                    moved |= other;
                }
                Now::Gone => {}
                Now::Unsure => return None,
            }
        }
        wires.sort_unstable();
        Some((wires, moved))
    }

    /// The entries that the command would make name another wire, each with the inputs of those that take its place, none when it
    /// goes. `copied`: as for [`copies`].
    fn rewritten(
        &self,
        names: &Names,
        renamed: &HashMap<&str, &str>,
        copied: &mut usize,
        is_read: &mut impl FnMut(&Entry) -> bool,
    ) -> Vec<(Id, Vec<Option<String>>)> {
        let now = &self.now;
        if now.list.is_empty() {
            // The route goes with the last wire of its value to the node. An entry that named none stays, but for the read that was replaced.
            return self
                .entries
                .iter()
                .filter(|entry| {
                    if entry.named.is_empty() {
                        entry.lost_read && entry.written.is_none()
                    } else {
                        entry.lost_endpoint.unwrap_or_else(|| !is_read(entry))
                    }
                })
                .map(|entry| (entry.id, Vec::new()))
                .collect();
        }
        let reached: Vec<Input> = self.reached.list.iter().map(|input| self.renamed(input, renamed)).collect();
        let before: HashSet<&Input> = reached.iter().collect();
        let new: Vec<&Input> = now.list.iter().filter(|input| !before.contains(input)).collect();
        // What the entries that write one input must name, found once for them all; none for those that stay as they are.
        let mut wanted: HashMap<Option<&Input>, Option<(Vec<usize>, bool)>> = HashMap::new();
        let mut taken: HashSet<usize> = HashSet::new();
        for entry in &self.entries {
            let written = entry.written.as_ref();
            if wanted.contains_key(&written) {
                continue;
            }
            let found = self.wanted(entry, &reached, &new, names);
            match &found {
                Some((_, true)) => {}
                Some((wires, false)) => taken.extend(wires),
                None => taken.extend(now.named(written, names).iter()),
            }
            wanted.insert(written, found);
        }
        for (written, found) in &mut wanted {
            let Some((wires, moved)) = found else { continue };
            // A wire has one entry (`LC5007`): the one that is its own, before the one that the header of the structure had.
            if *moved {
                wires.retain(|at| !taken.contains(at));
            }
            if !wires.is_empty() && *now.named(*written, names) == **wires {
                *found = None;
            }
        }
        let mut to = Vec::new();
        for entry in &self.entries {
            let Some(Some((wires, _))) = wanted.get(&entry.written.as_ref()) else { continue };
            if copies(copied, entry.points, wires.len()) {
                let input = |at: &usize| now.input_of(*at, entry.written.is_none(), &entry.value.1, names);
                to.push((entry.id, wires.iter().filter_map(input).collect()));
            }
        }
        to
    }
}

/// A loop's inner endpoints have statements of their own, but their routes end at the loop.
pub(crate) fn replaced_node(statement: &Statement, loc: &Loc, slot: Slot) -> Option<Loc> {
    let next =
        matches!(&statement.kind, StatementKind::Binding { targets, .. } if targets.iter().any(|t| matches!(t, labcraft_graph::Target::Next(..))));
    if matches!(slot, Slot::Until | Slot::Collect) || (slot == Slot::Value && next) { crate::wire::loop_of(loc).ok() } else { Some(loc.clone()) }
}

/// An entry without an input can name the wire to one of several same-named nodes by its source. For replacement
/// the command knows which node it edited, and the reads of all the nodes of that name decide whether the wire went.
fn destination<'i>(function: &Function, index: &'i Index, to: &TerminalRef, replaced: Option<&Loc>) -> Option<&'i Loc> {
    named_by(index, &to.node).or_else(|| {
        let loc = replaced.filter(|_| to.terminal.is_none())?;
        if scope::statement(function, loc).and_then(crate::wire::statement_node) != Some((to.node.name, to.node.is_label)) {
            return None;
        }
        let nodes = index.get(&(to.node.is_label, to.node.name))?;
        nodes.get(nodes.binary_search(loc).ok()?)
    })
}

/// An entry whose node the command changed: its id and the number of its points, what it writes in the text before and now, and its node in each.
type Changed<'a> = ((Id, usize), Texts, Texts, &'a Loc, &'a Loc);

/// The entries of `edit` from a value to a node that the command changed, with what it named in the text before, and
/// the wires of that text, drawn only when a node that an entry names changed.
fn touched(edit: &Edit, judge: &dyn Judge) -> Result<(Vec<Entry>, Option<Vec<WireDrawn>>), EditError> {
    if entries(edit).next().is_none() {
        return Ok((Vec::new(), None));
    }
    // The same text gives the same ids.
    let before = Edit::read(&edit.path, &edit.original, edit.limits())?;
    let (old, new) = (before.body_function()?, edit.body_function()?);
    // A notch that `layout` places brings a wire to its structure, or takes it away, with no line changed.
    let notches = |edit: &Edit, function: &Function| -> HashSet<(Id, Name)> {
        crate::notches::readers(edit, function).into_iter().map(|notch| (notch.structure, notch.name)).collect()
    };
    let notches_changed = notches(&before, old) != notches(edit, new);
    if old == new && !notches_changed {
        return Ok((Vec::new(), None));
    }
    let (old_index, new_index) = (fragment::index(old), fragment::index(new));
    let replaced = edit.replaced_input_of.as_ref();
    let old_replaced = replaced.and_then(|loc| {
        let id = scope::statement(new, loc)?.id;
        if scope::statement(old, loc).is_some_and(|statement| statement.id == id) {
            return Some(loc.clone());
        }
        scope::all(old).into_iter().find(|at| scope::statement(old, at).is_some_and(|statement| statement.id == id))
    });
    let was: HashMap<Id, (&TerminalRef, &TerminalRef)> = entries(&before).map(|(id, from, to, _)| (id, (from, to))).collect();
    // Whether the command changed a node, asked once: a structure is compared whole.
    let mut changed: HashMap<(&Loc, &Loc), bool> = HashMap::new();
    let mut found: Vec<Changed> = Vec::new();
    for (id, from, to, points) in entries(edit) {
        let Some(&(old_from, old_to)) = was.get(&id) else { continue };
        let (Some(old_loc), Some(loc)) = (destination(old, &old_index, old_to, old_replaced.as_ref()), destination(new, &new_index, to, replaced))
        else {
            continue;
        };
        let (old_texts, texts) = (texts_of(&before, old_from, old_to), texts_of(edit, from, to));
        // An input that the command wrote, the place of an element that moved up, is as the command wrote it.
        if old_texts.2 == texts.2
            && *changed.entry((old_loc, loc)).or_insert_with(|| {
                let now = scope::statement(new, loc);
                scope::statement(old, old_loc) != now || (notches_changed && now.is_some_and(is_structure))
            })
        {
            found.push(((id, points), old_texts, texts, old_loc, loc));
        }
    }
    if found.is_empty() {
        return Ok((Vec::new(), None));
    }
    let drawn = judge.wires(&edit.path, &edit.original);
    let asked: HashSet<&Loc> = found.iter().map(|(_, _, _, was, _)| *was).collect();
    let mut reached = Reached::new(&before, judge, old, &old_index, &drawn, &asked);
    // Some operands have no drawn wire. Compare the reads of the replaced node once for all its entries.
    let replaced_reads = found
        .iter()
        .find(|(_, _, _, _, loc)| edit.replaced_input_of.as_ref() == Some(*loc))
        .map(|(_, _, _, was, now)| (reads::of(&before, judge, old, &old_index, was), reads::of(edit, judge, new, &new_index, now)));
    let mut touched: Vec<Entry> = Vec::with_capacity(found.len());
    let mut nodes: HashMap<&Loc, Rc<Loc>> = HashMap::new();
    // What the entries that write one input name among the same wires, found once for them all.
    let mut known: HashMap<(*const Inputs, Option<Input>), Rc<[usize]>> = HashMap::new();
    for ((id, points), (old_value, ..), (value, _, input), old_loc, loc) in &found {
        let inputs = reached.inputs(old_value, old_loc);
        let written = input.as_deref().map(Input::read);
        let named = known
            .entry((Rc::as_ptr(&inputs), written.clone()))
            .or_insert_with(|| Rc::from(inputs.named(written.as_ref(), &reached.names).into_owned()))
            .clone();
        let lost_endpoint =
            (edit.replaced_input_of.as_ref() == Some(*loc)).then(|| replaced_reads.as_ref().is_some_and(|(_, now)| !now.contains(edit, value)));
        let lost_read = lost_endpoint == Some(true) && replaced_reads.as_ref().is_some_and(|(was, _)| was.contains(&before, old_value));
        touched.push(Entry {
            id: *id,
            value: (old_value.clone(), value.clone()),
            written,
            points: *points,
            node: Rc::clone(nodes.entry(loc).or_insert_with(|| Rc::new((*loc).clone()))),
            reached: inputs,
            named,
            lost_endpoint,
            lost_read,
        });
    }
    if touched.iter().all(|entry| !entry.lost_read && entry.named.is_empty()) {
        touched.clear();
    }
    Ok((touched, Some(drawn)))
}

/// Puts `to` in place of the entries of these ids: one entry per input, none when the list is empty.
pub(crate) fn rewrite(edit: &mut Edit, to: &HashMap<Id, Vec<Option<String>>>) {
    let Some(mut layout) = edit.file.layout.take() else { return };
    let mut items = Vec::with_capacity(layout.items.len());
    for item in layout.items {
        let Some(inputs) = to.get(&item.id) else {
            items.push(item);
            continue;
        };
        for (rank, input) in inputs.iter().enumerate() {
            let mut one: LayoutItem = item.clone();
            if rank > 0 {
                one.id = edit.id();
                one.comments = Attached::default();
            }
            if let LayoutKind::Wire { to, .. } = &mut one.kind {
                to.terminal = input.as_deref().map(|input| entry_of(edit, input));
            }
            items.push(one);
        }
    }
    layout.items = items;
    edit.file.layout = Some(layout);
}

/// After a command, each entry of `layout` that it left names the wire that it named before, or goes with that wire; a wire
/// that the command draws takes no route. `renamed`: what the command renamed. The wires of the text before, when it asked them.
pub(crate) fn routes(edit: &mut Edit, judge: &dyn Judge, renamed: &[Renamed]) -> Result<Option<Vec<WireDrawn>>, EditError> {
    let (entries, before) = touched(edit, judge)?;
    if entries.is_empty() {
        return Ok(before);
    }
    let drawn = judge.wires(&edit.path, &edit.render()?);
    let function = edit.body_function()?;
    let index = fragment::index(function);
    let asked: HashSet<&Loc> = entries.iter().map(|entry| &*entry.node).collect();
    let mut reached = Reached::new(edit, judge, function, &index, &drawn, &asked);
    let mut renamed: HashMap<&str, &str> =
        renamed.iter().filter(|renamed| renamed.file == edit.path).map(|renamed| (renamed.from.as_str(), renamed.to.as_str())).collect();
    // The start of an entry tells the new name of its value too.
    for entry in &entries {
        renamed.entry(&entry.value.0).or_insert(&entry.value.1);
    }
    let mut ends: Vec<Ends> = Vec::new();
    let mut of_ends: HashMap<(*const Inputs, *const Inputs), usize> = HashMap::new();
    for entry in &entries {
        let now = reached.inputs(&entry.value.1, &entry.node);
        let at = *of_ends.entry((Rc::as_ptr(&entry.reached), Rc::as_ptr(&now))).or_insert_with(|| {
            let structure = scope::statement(function, &entry.node).is_some_and(is_structure);
            ends.push(Ends { structure, reached: Rc::clone(&entry.reached), now, entries: Vec::new() });
            ends.len() - 1
        });
        if let Some(of) = ends.get_mut(at) {
            of.entries.push(entry);
        }
    }
    let mut copied = edit.points_copied;
    // A text that is not drawn shows no wire: what its nodes read tells which are left.
    let mut read: HashMap<Rc<Loc>, reads::Reads> = HashMap::new();
    let mut is_read = |entry: &Entry| {
        drawn.is_empty() && {
            let read = read.entry(Rc::clone(&entry.node)).or_insert_with(|| reads::of(&*edit, judge, function, &index, &entry.node));
            read.contains(edit, &entry.value.1)
        }
    };
    let mut to: HashMap<Id, Vec<Option<String>>> = HashMap::new();
    for of in &ends {
        to.extend(of.rewritten(&reached.names, &renamed, &mut copied, &mut is_read));
    }
    edit.points_copied = copied;
    if !to.is_empty() {
        rewrite(edit, &to);
        crate::layout::drop_empty(edit);
    }
    Ok(before)
}

/// The text that a command gives, from `before`: each wire keeps its route, then each junction follows its trunk.
pub(crate) fn finish(mut edit: Edit, before: &str, judge: &dyn Judge, limits: &Limits, renamed: &[Renamed]) -> Result<String, EditError> {
    // The wires are read from the drawing of the text as it is now, where the notches have their new names.
    crate::notches::follow(&mut edit)?;
    let drawn = routes(&mut edit, judge, renamed)?;
    let path = edit.path.clone();
    follow(&path, before, edit.finish()?, drawn, judge, limits)
}
