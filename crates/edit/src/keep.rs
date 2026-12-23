//! Each wire keeps its route (commands.md 9.1). An entry of `layout` without an input names the only wire of its value to its
//! node, or of several the one that reaches an input without a name (spec 11): a command that draws or removes another wire of
//! that value to that node changes what the entry names, though it did not touch it. So after every command, whichever it is,
//! each entry that was there before names the wire that it named, by its input when it must, or goes with that wire.

mod reads;

use std::collections::{HashMap, HashSet};

use labcraft_graph::{Attached, Function, Id, LayoutItem, LayoutKind, Rhs, Statement, StatementKind, Terminal, TerminalRef};
use labcraft_types::Limits;

use crate::fragment::{self, Index, named_by};
use crate::model::Edit;
use crate::places::{Slot, operand, reads};
use crate::refs::{NodeName, entry_of};
use crate::route::{Texts, follow, parts, texts_of};
use crate::scope::{self, Loc};
use crate::{EditError, Judge, Renamed, WireDrawn};

/// An entry that names more wires than this, the places of one value in an array, is left as it is *(proposed)*: each would
/// take an entry of its own.
const MOST_NAMED: usize = 64;

/// What a wire reaches of the node that an entry names, or the input that the entry writes.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Input {
    /// The selector of a `match` or a `handle`, which an entry writes as the place 0 (commands.md 9.2).
    Selector,
    /// The duration of the `timeout` of an `events`, which no entry names by an input (spec 11, 6.5).
    Duration,
    /// From inside a structure, its `until`, a `collect`, a `last` or a `yield`: no entry can name one of several.
    Inside,
    /// An element of an array or a value of a variant, by its place; a value of a variadic parameter, by its place in it.
    Place(Option<String>, u32),
    /// A parameter, a field, a carry, a clause, `after`, or the outer value that crosses the edge.
    Named(String),
}

impl Input {
    /// From its text after the node: `b`, `1`, `errs.1`.
    fn read(text: &str) -> Input {
        let (param, piece) = text.rsplit_once('.').map_or((None, text), |(param, piece)| (Some(param.to_owned()), piece));
        Terminal::place_of(piece).map_or_else(|| Input::Named(text.to_owned()), |place| Input::Place(param, place))
    }

    /// Its text in an entry that names it; none for one that no entry names by an input.
    fn written(&self) -> Option<String> {
        match self {
            Input::Selector => Some("0".to_owned()),
            Input::Duration | Input::Inside => None,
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

/// The inputs of a node that one value reaches, one per wire drawn.
struct Inputs {
    list: Vec<Input>,
    /// The places in `list` of those that an entry names by each input that it can write: a value of a variadic parameter by
    /// its place in it, and by the parameter alone.
    written: HashMap<Input, Vec<usize>>,
}

/// The entries from one value to one node that the command changed.
struct Ends {
    /// The value before the command, and now.
    value: (String, String),
    node: Loc,
    /// Whether the node is a structure, whose inputs bear the names of values.
    structure: bool,
    /// What the value reached before the command.
    reached: Inputs,
    entries: Vec<Entry>,
    lost_endpoint: bool,
    lost_read: bool,
}

struct Entry {
    id: Id,
    /// Its input as the file writes it now.
    written: Option<Input>,
    /// The wires that it named, among the inputs that its value reached.
    named: Vec<usize>,
}

/// The `wire` entries of a file, each by its id.
fn entries(edit: &Edit) -> impl Iterator<Item = (Id, &TerminalRef, &TerminalRef)> {
    edit.file.layout.iter().flat_map(|layout| &layout.items).filter_map(|item| match &item.kind {
        LayoutKind::Wire { from, to, .. } => Some((item.id, from, to)),
        _ => None,
    })
}

fn is_structure(statement: &Statement) -> bool {
    matches!(&statement.kind, StatementKind::Binding { value: Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) | Rhs::For(_) | Rhs::Loop(_), .. })
}

/// The wires drawn by their value and the node that they reach.
type ByEnds<'a> = HashMap<(&'a str, &'a Loc), Vec<Drawn<'a>>>;

/// The body of a wire drawn, and its input as the drawing names it.
type Drawn<'a> = (usize, Option<&'a str>);

struct Reached<'a> {
    edit: &'a Edit,
    function: &'a Function,
    wires: ByEnds<'a>,
}

impl<'a> Reached<'a> {
    fn new(edit: &'a Edit, function: &'a Function, index: &'a Index, drawn: &'a [WireDrawn]) -> Reached<'a> {
        let mut wires = ByEnds::new();
        for wire in drawn {
            let Some((value, node, input)) = parts(&wire.name) else { continue };
            let node = NodeName::parse(node);
            let found = edit.names.find(&node.text).and_then(|name| index.get(&(node.is_label, name))).map(Vec::as_slice);
            if let Some([loc]) = found {
                wires.entry((value, loc)).or_default().push((wire.body, input));
            }
        }
        Reached { edit, function, wires }
    }

    /// The inputs of the node at `loc` that `value` reaches, one per wire.
    fn inputs(&self, value: &str, loc: &Loc) -> Inputs {
        let Some(wires) = self.wires.get(&(value, loc)) else { return Inputs::new(Vec::new()) };
        let statement = scope::statement(self.function, loc);
        let selector = statement.and_then(|statement| operand(statement, Slot::Selector));
        // `h.timeout` is the duration, unless the value is named `timeout`: a notifier, or one that crosses the edge.
        let events = statement.is_some_and(|statement| matches!(&statement.kind, StatementKind::Binding { value: Rhs::Events(_), .. }));
        // The selector is drawn `n -> m`, or `n -> m.0` when `m` is also an output of the function (commands.md 9.2).
        let unnamed = |input: &Option<&str>| input.is_none_or(|input| selector.is_some() && input == "0");
        // Its wire is in the frame that holds the structure, the others without a name in its arms.
        let selected = selector.is_some_and(|operand| self.edit.names.find(value).is_some_and(|name| reads(operand, name)));
        let outside = wires.iter().enumerate().filter(|(_, (_, input))| selected && unnamed(input)).min_by_key(|(_, (body, _))| *body);
        let outside = outside.map(|(at, _)| at);
        let list = wires
            .iter()
            .enumerate()
            .map(|(at, (_, input))| match input {
                _ if outside == Some(at) => Input::Selector,
                Some("timeout") if events && value != "timeout" => Input::Duration,
                Some(input) if !unnamed(&Some(input)) => Input::read(input),
                _ => Input::Inside,
            })
            .collect();
        Inputs::new(list)
    }
}

/// The places of the inputs that `fits` takes.
fn places(inputs: &[Input], fits: impl Fn(&Input) -> bool) -> Vec<usize> {
    inputs.iter().enumerate().filter(|(_, input)| fits(input)).map(|(at, _)| at).collect()
}

impl Inputs {
    fn new(list: Vec<Input>) -> Inputs {
        let mut written: HashMap<Input, Vec<usize>> = HashMap::new();
        for (at, input) in list.iter().enumerate() {
            match input {
                Input::Selector => written.entry(Input::Place(None, 0)).or_default().push(at),
                Input::Duration | Input::Inside => {}
                Input::Place(None, _) | Input::Named(_) => written.entry(input.clone()).or_default().push(at),
                Input::Place(Some(param), _) => {
                    written.entry(input.clone()).or_default().push(at);
                    written.entry(Input::Named(param.clone())).or_default().push(at);
                }
            }
        }
        Inputs { list, written }
    }

    /// The wires that an entry with the input `written` names, read as spec 11 reads it: several only when they count as one, the
    /// same value in several places of one array or of one parameter.
    fn named(&self, written: Option<&Input>) -> Vec<usize> {
        let as_one = |found: Vec<usize>| -> Vec<usize> {
            let mut params = found.iter().filter_map(|&at| self.list.get(at)).map(|input| match input {
                Input::Place(param, _) => Some(param),
                _ => None,
            });
            let first = params.next().flatten();
            if found.len() == 1 || (first.is_some() && params.all(|param| param == first)) { found } else { Vec::new() }
        };
        if let Some(written) = written {
            return as_one(self.written.get(written).cloned().unwrap_or_default());
        }
        let found = as_one((0..self.list.len()).collect());
        if !found.is_empty() {
            return found;
        }
        // With several wires, the one that reaches an input without a name.
        as_one(places(&self.list, |input| !matches!(input, Input::Named(_) | Input::Place(Some(_), _))))
    }

    /// Those that are `wanted`: none, one, or several that no entry tells apart.
    fn find(&self, wanted: &Input) -> Vec<usize> {
        match wanted {
            Input::Place(..) | Input::Named(_) => self.written.get(wanted).cloned().unwrap_or_default(),
            Input::Selector | Input::Duration | Input::Inside => places(&self.list, |input| input == wanted),
        }
    }

    /// The input by which an entry names the wire `at` alone, left out when it can be and `short`, or to the selector; none when
    /// no entry can.
    fn input_of(&self, at: usize, short: bool) -> Option<Option<String>> {
        let input = self.list.get(at)?;
        let own = input.written();
        let either = if short || *input == Input::Selector { [None, own] } else { [own, None] };
        either.into_iter().find(|written| self.named(written.as_deref().map(Input::read).as_ref()) == [at])
    }
}

impl Ends {
    /// The input `input` as the command renamed it. The value that crosses the edge of a structure names its input, so both are
    /// renamed together, and so is a carry; a parameter or a field bears no name of a value, whatever the two are called.
    fn renamed(&self, input: &Input, now: &Inputs, renamed: &HashMap<&str, &str>) -> Input {
        match input {
            Input::Named(name) if self.structure && *name == self.value.0 => Input::Named(self.value.1.clone()),
            Input::Named(name) if self.structure && !now.written.contains_key(input) => {
                Input::Named((*renamed.get(name.as_str()).unwrap_or(&name.as_str())).to_owned())
            }
            other => other.clone(),
        }
    }

    /// Where the wire that reached `was` is, among those that its value reaches now; `new`, those that it did not reach before.
    fn follow(&self, was: &Input, now: &Inputs, new: &[&Input]) -> Now {
        match now.find(was).as_slice() {
            [one] => return Now::At(*one, false),
            [] => {}
            _ => return Now::Gone,
        }
        // The selector serves as the notch of its value, one wire outside for both (spec 11), and so does the duration of a
        // `timeout`: a value that becomes one of them, or that is it no more, keeps that wire.
        let crossing = Input::Named(self.value.1.clone());
        let header = |input: &Input| matches!(input, Input::Selector | Input::Duration);
        let other = match was {
            _ if !self.structure => Vec::new(),
            was if header(was) => now.find(&crossing),
            was if *was == crossing => places(&now.list, header),
            _ => Vec::new(),
        };
        if let [one] = other.as_slice() {
            return Now::At(*one, true);
        }
        let may_be = new.iter().any(|input| match (was, input) {
            (Input::Place(param, _), Input::Place(other, _)) => param == other,
            (Input::Named(_), Input::Named(_)) => !self.structure || **input != crossing,
            _ => false,
        });
        if may_be { Now::Unsure } else { Now::Gone }
    }

    /// The entries that the command would make name another wire, each with the inputs of those that take its place, none when it
    /// goes.
    fn rewritten(&self, now: &Inputs, renamed: &HashMap<&str, &str>) -> Vec<(Id, Vec<Option<String>>)> {
        if now.list.is_empty() {
            // Replacing the last read drops its route. Other commands decide which disconnected entries to keep.
            return self
                .entries
                .iter()
                .filter(|entry| self.lost_endpoint && (!entry.named.is_empty() || (self.lost_read && entry.written.is_none())))
                .map(|entry| (entry.id, Vec::new()))
                .collect();
        }
        let reached: Vec<Input> = self.reached.list.iter().map(|input| self.renamed(input, now, renamed)).collect();
        let before: HashSet<&Input> = reached.iter().collect();
        let new: Vec<&Input> = now.list.iter().filter(|input| !before.contains(input)).collect();
        // The wires that each entry must name; none for one that stays as it is, with those that it names.
        let mut wanted: Vec<(&Entry, Vec<usize>, bool)> = Vec::new();
        let mut taken: HashSet<usize> = HashSet::new();
        'entries: for entry in &self.entries {
            let mut wires = Vec::new();
            let mut moved = false;
            if !entry.named.is_empty() && entry.named.len() <= MOST_NAMED {
                for was in entry.named.iter().filter_map(|&at| reached.get(at)) {
                    match self.follow(was, now, &new) {
                        Now::At(at, other) => {
                            wires.push(at);
                            moved |= other;
                        }
                        Now::Gone => {}
                        Now::Unsure => {
                            taken.extend(now.named(entry.written.as_ref()));
                            continue 'entries;
                        }
                    }
                }
                wires.sort_unstable();
                if !moved {
                    taken.extend(&wires);
                }
                wanted.push((entry, wires, moved));
            } else {
                taken.extend(now.named(entry.written.as_ref()));
            }
        }
        wanted
            .into_iter()
            .filter_map(|(entry, mut wires, moved)| {
                // A wire has one entry (`LC5007`): the one that is its own, before the one that the header of the structure had.
                if moved {
                    wires.retain(|at| !taken.contains(at));
                }
                if !wires.is_empty() && now.named(entry.written.as_ref()) == wires {
                    return None;
                }
                Some((entry.id, wires.into_iter().filter_map(|at| now.input_of(at, entry.written.is_none())).collect()))
            })
            .collect()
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

/// The entries of `edit` from a value to a node that the command changed, with what it named in the text before, and
/// the wires of that text, drawn only when a node that an entry names changed.
fn touched(edit: &Edit, judge: &dyn Judge) -> Result<(Vec<Ends>, Option<Vec<WireDrawn>>), EditError> {
    if entries(edit).next().is_none() {
        return Ok((Vec::new(), None));
    }
    // The same text gives the same ids.
    let before = Edit::read(&edit.path, &edit.original, edit.limits())?;
    let (old, new) = (before.body_function()?, edit.body_function()?);
    if old == new {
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
    let was: HashMap<Id, (&TerminalRef, &TerminalRef)> = entries(&before).map(|(id, from, to)| (id, (from, to))).collect();
    // Whether the command changed a node, asked once: a structure is compared whole.
    let mut changed: HashMap<(&Loc, &Loc), bool> = HashMap::new();
    let mut found: Vec<(Id, Texts, Texts, &Loc, &Loc)> = Vec::new();
    for (id, from, to) in entries(edit) {
        let Some(&(old_from, old_to)) = was.get(&id) else { continue };
        let (Some(old_loc), Some(loc)) = (destination(old, &old_index, old_to, old_replaced.as_ref()), destination(new, &new_index, to, replaced))
        else {
            continue;
        };
        let (old_texts, texts) = (texts_of(&before, old_from, old_to), texts_of(edit, from, to));
        // An input that the command wrote, the place of an element that moved up, is as the command wrote it.
        if old_texts.2 == texts.2 && *changed.entry((old_loc, loc)).or_insert_with(|| scope::statement(old, old_loc) != scope::statement(new, loc)) {
            found.push((id, old_texts, texts, old_loc, loc));
        }
    }
    if found.is_empty() {
        return Ok((Vec::new(), None));
    }
    let drawn = judge.wires(&edit.path, &edit.original);
    let reached = Reached::new(&before, old, &old_index, &drawn);
    // Some operands have no drawn wire. Compare the reads of the replaced node once for all its entries.
    let replaced_reads = found
        .iter()
        .find(|(_, _, _, _, loc)| edit.replaced_input_of.as_ref() == Some(*loc))
        .map(|(_, _, _, was, now)| (reads::of(&before, judge, old, &old_index, was), reads::of(edit, judge, new, &new_index, now)));
    let mut ends: Vec<Ends> = Vec::new();
    let mut of_ends: HashMap<(String, String, &Loc), usize> = HashMap::new();
    for (id, (old_value, ..), (value, _, input), old_loc, loc) in found {
        let at = *of_ends.entry((old_value.clone(), value.clone(), loc)).or_insert_with(|| {
            let structure = scope::statement(new, loc).is_some_and(is_structure);
            let reached = reached.inputs(&old_value, old_loc);
            let lost_endpoint = edit.replaced_input_of.as_ref() == Some(loc)
                && replaced_reads.as_ref().is_some_and(|(_, now)| edit.names.find(&value).is_none_or(|name| !now.contains(&name)));
            let lost_read = lost_endpoint
                && replaced_reads.as_ref().is_some_and(|(was, _)| before.names.find(&old_value).is_some_and(|name| was.contains(&name)));
            ends.push(Ends { value: (old_value, value), node: loc.clone(), structure, reached, entries: Vec::new(), lost_endpoint, lost_read });
            ends.len() - 1
        });
        let Some(of) = ends.get_mut(at) else { continue };
        let written = input.as_deref().map(Input::read);
        let named = of.reached.named(written.as_ref());
        of.entries.push(Entry { id, written, named });
    }
    ends.retain(|of| of.lost_read || of.entries.iter().any(|entry| !entry.named.is_empty()));
    Ok((ends, Some(drawn)))
}

/// Puts `to` in place of the entries of these ids: one entry per input, none when the list is empty.
fn rewrite(edit: &mut Edit, to: &HashMap<Id, Vec<Option<String>>>) {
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
    crate::layout::drop_empty(edit);
}

/// After a command, each entry of `layout` that it left names the wire that it named before, or goes with that wire; a wire
/// that the command draws takes no route. `renamed`: what the command renamed. The wires of the text before, when it asked them.
pub(crate) fn routes(edit: &mut Edit, judge: &dyn Judge, renamed: &[Renamed]) -> Result<Option<Vec<WireDrawn>>, EditError> {
    let (found, before) = touched(edit, judge)?;
    if found.is_empty() {
        return Ok(before);
    }
    let drawn = judge.wires(&edit.path, &edit.render()?);
    let function = edit.body_function()?;
    let index = fragment::index(function);
    let reached = Reached::new(edit, function, &index, &drawn);
    let renamed: HashMap<&str, &str> =
        renamed.iter().filter(|renamed| renamed.file == edit.path).map(|renamed| (renamed.from.as_str(), renamed.to.as_str())).collect();
    let to: HashMap<Id, Vec<Option<String>>> = found.iter().flat_map(|of| of.rewritten(&reached.inputs(&of.value.1, &of.node), &renamed)).collect();
    if !to.is_empty() {
        rewrite(edit, &to);
    }
    Ok(before)
}

/// The text that a command gives, from `before`: each wire keeps its route, then each junction follows its trunk.
pub(crate) fn finish(mut edit: Edit, before: &str, judge: &dyn Judge, limits: &Limits, renamed: &[Renamed]) -> Result<String, EditError> {
    let drawn = routes(&mut edit, judge, renamed)?;
    let path = edit.path.clone();
    follow(&path, before, edit.finish()?, drawn, judge, limits)
}
