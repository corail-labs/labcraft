//! The names that the editor gives (visual notation N-14) and the renames that follow the gestures (2.4): a value renamed
//! is renamed in its line, in every reader that sees it, and in `layout`.

use std::collections::{BTreeSet, HashMap, HashSet};

pub(crate) use labcraft_format::fresh;
use labcraft_format::{is_name, numbering_after};
use labcraft_graph::{Arg, ClauseKind, Id, LayoutKind, OrderRef, Pattern, Rhs, Statement, StatementKind, Target, Terminal};
use labcraft_types::Name;

use crate::delete::{Reader, readers};
use crate::model::Edit;
use crate::places::{Slot, args, args_mut, operand, operand_mut, read_names, reads, rename_read, value_places};
use crate::scope::{self, Bound, Value};
use crate::{Callable, EditError, Judge, Kind};

/// Every name that a new value or label of the function would meet: its inputs and outputs, its values and labels in
/// every body, and the libraries it uses, whose calls a value of that name would hide.
pub(crate) fn taken(edit: &Edit) -> BTreeSet<String> {
    let mut taken = BTreeSet::new();
    let Some(function) = edit.function() else { return taken };
    for param in &function.signature.params {
        taken.insert(edit.text(param.name).to_owned());
    }
    for output in &function.signature.outputs {
        taken.insert(edit.text(output.name).to_owned());
    }
    for value in scope::values(function) {
        taken.insert(edit.text(value.name).to_owned());
    }
    for (label, _) in scope::labels(function) {
        taken.insert(edit.text(label).to_owned());
    }
    taken.extend(crate::imports::imported(edit));
    taken
}

/// The names that R-1 refuses to a value, those of the libraries apart, which [`taken`] has: the types of the library that a path
/// can name, the element parameters, and the elements of the panel but one that shows an input or an output.
pub(crate) fn refused(edit: &Edit, judge: &dyn Judge) -> BTreeSet<String> {
    let mut refused = edit.refused_types(judge).clone();
    let Some(function) = edit.function() else { return refused };
    let (params, outputs) = (&function.signature.params, &function.signature.outputs);
    let shown: HashSet<Name> = params.iter().map(|param| param.name).chain(outputs.iter().map(|output| output.name)).collect();
    let items = edit.file.panel.iter().flat_map(|panel| &panel.items).map(|item| item.name).filter(|name| !shown.contains(name));
    let elements = params.iter().filter(|param| param.element).map(|param| param.name).chain(items);
    refused.extend(elements.map(|name| edit.text(name).to_owned()));
    refused
}

/// The names that the name of a value given by a command avoids (N-14): those [`taken`] and those [`refused`]. A name that the
/// caller types avoids only those [`taken`], and `check` judges it for the rest; so does a label, which is no value.
pub(crate) fn taken_for_a_value(edit: &Edit, judge: &dyn Judge) -> BTreeSet<String> {
    let mut taken = taken(edit);
    taken.extend(refused(edit, judge));
    taken
}

/// The name of a copy of the constant `name`, which nobody chose, given for an input called `base`: the next number after
/// its own that is free, `constant10` after `constant9` (notation 2.7, "Its name"; N-14).
pub(crate) fn fresh_copy(name: &str, base: &str, taken: &BTreeSet<String>) -> Option<String> {
    let (stem, gap, next) = numbering_after(name, base)?;
    // Up to the last number, which a name may already hold: past it, none, and the caller numbers the name as any other.
    (next..=u64::MAX).map(|n| format!("{stem}{gap}{n}")).find(|name| !taken.contains(name))
}

/// One name of the language, or `name.invalid` of `parameter`.
pub(crate) fn valid(text: &str, parameter: &'static str) -> Result<(), EditError> {
    if is_name(text) {
        return Ok(());
    }
    Err(EditError::new("name.invalid", format!("`{}` is not a name: a letter, then letters, digits and `_`, and no reserved word", crate::cut(text)))
        .of(parameter))
}

/// A name that the caller gives: one name of the language, free in the function.
pub(crate) fn given(text: &str, taken: &BTreeSet<String>, parameter: &'static str) -> Result<String, EditError> {
    valid(text, parameter)?;
    if taken.contains(text) {
        return Err(EditError::new("name.taken", format!("`{}` is already a name of this function", crate::cut(text))).of(parameter));
    }
    Ok(text.to_owned())
}

/// `StepResult` gives `step_result`: the name of a value of a type.
pub fn of_type(type_name: &str) -> String {
    let mut name = String::with_capacity(type_name.len() + 4);
    for (index, c) in type_name.chars().enumerate() {
        if c.is_uppercase() {
            if index > 0 && !name.ends_with('_') {
                name.push('_');
            }
            name.extend(c.to_lowercase());
        } else {
            name.push(c);
        }
    }
    if is_name(&name) { name } else { format!("{name}_value") }
}

/// The name of an output that says nothing of its value: the node takes its name from its function (N-14).
const SAYS_NOTHING: &str = "result";

/// What the outputs of `core` that say nothing give: `sum`, `product` (N-14). Another function gives its own name.
const RESULTS: &[(&str, &str)] = &[("add", "sum"), ("sub", "difference"), ("mul", "product"), ("div", "ratio")];

/// The base of the name of an output of a node that calls `call` (N-14).
pub(crate) fn of_output(callable: &Callable, call: &str, index: usize) -> Option<String> {
    let output = callable.outputs.get(index)?;
    match callable.kind {
        Kind::Struct | Kind::Variant => Some(of_type(output)),
        Kind::Function => Some(of_function_output(output, call)),
    }
}

/// The base of the name of the output `output` of a function, called as `call` writes it (N-14): `lt` for the `result` of
/// `core.lt`. The name of the output itself when it says something, or when `call` is empty, for a call not known.
pub fn of_function_output(output: &str, call: &str) -> String {
    if output != SAYS_NOTHING || call.is_empty() {
        return output.to_owned();
    }
    let function = call.rsplit('.').next().unwrap_or(call);
    let library_is_core = call.split('.').next() == Some("core");
    let from_table = RESULTS.iter().find(|(name, _)| library_is_core && *name == function).map(|(_, given)| (*given).to_owned());
    from_table.unwrap_or_else(|| function.to_owned())
}

/// Renames a value bound by a line: the target, every reader that sees it, and the entries of `layout` that name it.
pub(crate) fn rename(edit: &mut Edit, judge: &dyn Judge, value: &Value, to: Name) -> Result<(), EditError> {
    // Beside another value of the name, which keeps its entries.
    let named = scope::values(edit.body_function()?).iter().filter(|other| other.name == value.name).count();
    let entries = if named > 1 { Some(crate::fragment::entries_of(edit, judge, value)?) } else { None };
    rename_with_readers(edit, judge, value, to)?;
    match entries {
        Some(entries) => rename_ends(edit, (value.name, to), false, |entry| entries.get(&entry).copied().unwrap_or_default()),
        None => rename_in_layout(edit, value.name, to, false),
    }
    Ok(())
}

/// [`rename`] without the entries of `layout`.
pub(crate) fn rename_with_readers(edit: &mut Edit, judge: &dyn Judge, value: &Value, to: Name) -> Result<(), EditError> {
    if !matches!(value.bound, Bound::Line(..)) {
        return Err(EditError::internal("only a value of a line is renamed"));
    }
    // The output of an input of its name (R-2): reading the name reads the input, so no reader follows the rename.
    if !scope::binds_the_output_of_an_input(edit.body_function()?, value) {
        rename_reads(edit, judge, value, to)?;
    }
    rename_target(edit, value, to)
}

/// The target of the line of `value` named `to`, and nothing else: no reader follows, as when the value gives an output that shares
/// its name with an input, which the readers of that name read (R-2).
pub(crate) fn rename_target(edit: &mut Edit, value: &Value, to: Name) -> Result<(), EditError> {
    if let Bound::Line(loc, index) = &value.bound
        && let Some(statement) = scope::statement_mut(edit.body_function_mut()?, loc)
        && let StatementKind::Binding { targets, .. } = &mut statement.kind
        && let Some(Target::Name(_, name)) = targets.get_mut(*index)
    {
        *name = to;
    }
    Ok(())
}

/// Each place that reads `value`, each `after:` that waits for it and each arm of an `events` that waits on it, reads `to`
/// instead.
pub(crate) fn rename_reads(edit: &mut Edit, judge: &dyn Judge, value: &Value, to: Name) -> Result<(), EditError> {
    let from = value.name;
    let found = readers(edit, judge, edit.body_function()?, value, &[]);
    let function = edit.body_function_mut()?;
    for reader in found {
        let Some(statement) = scope::statement_mut(function, reader.loc()) else { continue };
        match reader {
            Reader::Slot(_, slot) => {
                if let Some(operand) = operand_mut(statement, slot) {
                    rename_read(operand, from, to);
                }
            }
            Reader::After(_) => {
                if let Some(args) = args_mut(statement) {
                    rename_after(args, from, to);
                }
            }
            // An `events` whose frame sees the value names it by the source of an arm (spec 6.5), which no operand holds.
            Reader::Source(_, arm) => {
                if let StatementKind::Binding { value: Rhs::Events(events), .. } = &mut statement.kind
                    && let Some(Pattern::Source { source, .. }) = events.arms.get_mut(arm).map(|arm| &mut arm.pattern)
                {
                    source.first = to;
                }
            }
        }
    }
    Ok(())
}

/// In one walk of the function, each place that reads the name `from` in a body that `seen` takes reads `to` instead; with `waits`, so
/// does each `after:` and each source of an arm there. [`rename_reads`] looks through the bodies around each reader: this one is for a
/// value that many places read.
pub(crate) fn rename_where_read(
    edit: &mut Edit,
    judge: &dyn Judge,
    (from, to): (Name, Name),
    waits: bool,
    seen: impl Fn(&[scope::Step]) -> bool,
) -> Result<(), EditError> {
    let places = value_places(edit, judge, edit.body_function()?, |name, seen_in| name == from && seen(seen_in));
    let function = edit.body_function_mut()?;
    for (loc, read) in places {
        let Some(statement) = scope::statement_mut(function, &loc) else { continue };
        for (slot, _) in read {
            if let Some(operand) = operand_mut(statement, slot) {
                rename_read(operand, from, to);
            }
        }
        if waits && seen(&loc.body) {
            if let Some(args) = args_mut(statement) {
                rename_after(args, from, to);
            }
            rename_sources(statement, from, to);
        }
    }
    Ok(())
}

/// The renames of several names: for each name, the value it takes in each body that binds it (see [`rename_in_bodies`]).
pub(crate) type Renames = HashMap<Name, HashMap<scope::BodyPath, Name>>;

/// The slots of a statement that read a value, each with the body it is read in.
type Slots = Vec<(Slot, scope::BodyPath)>;

/// The names that the readers of each node (a name and whether it is a label) now read, by the name of the value they read.
type Reached = HashMap<(Name, (Name, bool)), HashSet<Option<Name>>>;

/// Renames the values named by the keys of `renames` that the bodies given for each name bind, by a line or at their head (a
/// pattern, an `in` clause, a carry), each to its own name, in one walk of the function for all the names: what binds them,
/// their readers, the routes of the wires to those, and the input of a loop that a clause names. The values of a name in the
/// other bodies keep it.
pub(crate) fn rename_in_bodies(edit: &mut Edit, judge: &dyn Judge, renames: &Renames) -> Result<(), EditError> {
    let nodes = crate::fragment::nodes_named(edit, judge, |name| renames.contains_key(&name))?;
    let function = edit.body_function()?.clone();
    // The bodies that bind each name: a reader sees the value of the nearest of them (R-3).
    let mut binders: HashMap<Name, HashSet<scope::BodyPath>> = HashMap::new();
    for value in scope::values(&function) {
        if renames.contains_key(&value.name) {
            binders.entry(value.name).or_default().insert(value.seen_in);
        }
    }
    // The value of `name` that a reader in the body `reader` sees, the nearest (R-3): its new name, none when it keeps it.
    let seen = |name: Name, reader: &[scope::Step]| -> Option<Option<Name>> {
        let found = binders.get(&name)?;
        let path = (0..=reader.len()).rev().filter_map(|depth| reader.get(..depth)).find(|path| found.contains(*path))?;
        Some(renames.get(&name)?.get(path).copied())
    };
    // A `next`, a `collect` and an `until` have no node: their wires end at their loop (spec 11).
    let node_of = |loc: &scope::Loc, statement: &Statement| {
        crate::wire::statement_node(statement).or_else(|| {
            let (last, body) = loc.body.split_last().filter(|_| crate::fragment::loop_only(statement))?;
            crate::wire::statement_node(scope::statement(&function, &scope::Loc { body: body.to_vec(), index: last.stmt })?)
        })
    };
    // The bodies of the heads and of the `next` lines that each body path renames, by the names.
    let mut heads_at: HashMap<scope::BodyPath, Vec<Name>> = HashMap::new();
    for (name, bodies) in renames {
        for path in bodies.keys() {
            heads_at.entry(path.clone()).or_default().push(*name);
        }
    }
    // Each statement with the names it touches, and the slots that read each of them.
    let mut plan: Vec<(scope::Loc, Vec<(Name, Slots)>)> = Vec::new();
    for (loc, found) in value_places(edit, judge, &function, |name, _| renames.contains_key(&name)) {
        let Some(before) = scope::statement(&function, &loc) else { continue };
        let mut touched: Vec<Name> = Vec::new();
        for (slot, _) in &found {
            if let Some(operand) = operand(before, *slot) {
                read_names(operand, &mut touched);
            }
        }
        for arg in args(before).unwrap_or_default() {
            if let Arg::After { refs, .. } = arg {
                for reference in refs {
                    if let OrderRef::Value(operand) = reference {
                        read_names(operand, &mut touched);
                    }
                }
            }
        }
        touched.extend(crate::delete::sources(before).into_iter().map(|(_, source)| source));
        if let StatementKind::Binding { value, .. } = &before.kind {
            let bodies = match value {
                Rhs::For(_) | Rhs::Loop(_) => 1,
                _ => value.arms().len(),
            };
            for sub in 0..bodies {
                touched.extend(heads_at.get(&loc.sub(sub)).into_iter().flatten());
            }
        }
        // The names that this line binds: the other renamed names of its body are not read or bound here.
        touched.extend(crate::scope::targets(before).into_iter().filter(|name| renames.contains_key(name)));
        let names: HashSet<Name> = touched.into_iter().filter(|name| renames.contains_key(name)).collect();
        let by_name = names
            .into_iter()
            .map(|name| {
                let read: Vec<(Slot, scope::BodyPath)> =
                    found.iter().filter(|(slot, _)| operand(before, *slot).is_some_and(|operand| reads(operand, name))).cloned().collect();
                (name, read)
            })
            .collect();
        plan.push((loc, by_name));
    }
    // By node, the names that its readers now read: an entry that can name two of these wires stays as it is.
    let mut reached: Reached = HashMap::new();
    let mut holders: HashMap<(Name, (Name, bool)), Name> = HashMap::new();
    let function_mut = edit.body_function_mut()?;
    for (loc, by_name) in plan {
        let Some(before) = scope::statement(&function, &loc) else { continue };
        let Some(statement) = scope::statement_mut(function_mut, &loc) else { continue };
        let node = node_of(&loc, before);
        for (name, read) in by_name {
            let Some(bodies) = renames.get(&name) else { continue };
            let mut reads_now = |now: Option<Name>| {
                if let Some(node) = node {
                    reached.entry((name, node)).or_default().insert(now);
                }
            };
            for (slot, seen_in) in read {
                let Some(now) = seen(name, &seen_in) else { continue };
                reads_now(now);
                if let Some(to) = now
                    && let Some(operand) = operand_mut(statement, slot)
                {
                    rename_read(operand, name, to);
                }
            }
            // The `after:` of a call and the source of an arm are read in the body of the statement (spec 6.5).
            if crate::delete::after_reads(before, name, false) || crate::delete::sources(before).iter().any(|(_, source)| *source == name) {
                let now = seen(name, &loc.body).flatten();
                reads_now(now);
                if let Some(to) = now {
                    if let Some(args) = args_mut(statement) {
                        rename_after(args, name, to);
                    }
                    rename_sources(statement, name, to);
                }
            }
            if let StatementKind::Binding { value, .. } = &before.kind {
                let count = match value {
                    Rhs::For(_) | Rhs::Loop(_) => 1,
                    _ => value.arms().len(),
                };
                for sub in 0..count {
                    if let Some(to) = bodies.get(&loc.sub(sub)) {
                        rename_head(statement, sub, name, *to);
                        if let Some(node) = node.filter(|_| matches!(value, Rhs::For(_) | Rhs::Loop(_))) {
                            holders.insert((name, node), *to);
                        }
                    }
                }
            }
            if let Some(to) = bodies.get(&loc.body)
                && let StatementKind::Binding { targets, .. } = &mut statement.kind
            {
                for target in targets.iter_mut() {
                    if let Target::Name(_, target_name) = target
                        && *target_name == name
                    {
                        *target_name = *to;
                    }
                }
            }
        }
    }
    for item in edit.file.layout.iter_mut().flat_map(|layout| &mut layout.items) {
        let LayoutKind::Wire { from: start, to: end, .. } = &mut item.kind else { continue };
        let node = (end.node.name, end.node.is_label);
        if !start.node.is_label
            && let Some(names) = reached.get(&(start.node.name, node)).filter(|names| names.len() == 1)
            && let Some(Some(to)) = names.iter().next()
        {
            start.node.name = *to;
        }
        let terminal = match end.terminal {
            Some(Terminal::Name(name)) => Some(name),
            _ => None,
        };
        if let Some(name) = terminal
            && let Some(to) = holders.get(&(name, node))
        {
            end.terminal = Some(Terminal::Name(*to));
        }
    }
    crate::fragment::follow_names(edit, &nodes)
}

/// The arms of an `events` whose source is `from` wait on `to` (spec 6.5): a notifier whose value takes another name in a walk
/// of the function, or that gives way to another value, or an element that `panel.rename` renames. A source of one segment
/// only.
pub(crate) fn rename_sources(statement: &mut Statement, from: Name, to: Name) {
    rename_each_source(statement, |name| (name == from).then_some(to));
}

/// [`rename_sources`] of several names in one walk of the arms: `to` gives the new name of a source, none for one that keeps its name.
pub(crate) fn rename_each_source(statement: &mut Statement, mut to: impl FnMut(Name) -> Option<Name>) {
    let StatementKind::Binding { value: Rhs::Events(events), .. } = &mut statement.kind else { return };
    for arm in &mut events.arms {
        if let Pattern::Source { source, .. } = &mut arm.pattern
            && source.rest.is_empty()
            && let Some(name) = to(source.first)
        {
            source.first = name;
        }
    }
}

/// The `after:` of a call that wait for the value `from` wait for `to`.
pub(crate) fn rename_after(args: &mut [Arg], from: Name, to: Name) {
    for arg in args.iter_mut() {
        if let Arg::After { refs, .. } = arg {
            for reference in refs.iter_mut() {
                if let OrderRef::Value(operand) = reference {
                    rename_read(operand, from, to);
                }
            }
        }
    }
}

/// Renames every value of the function named `from`, wherever it is bound (a line, a pattern, an `in` clause, a carry
/// and its `next` lines), with every reader of that name ([`rename_where_read`]) and the entries of `layout`. Only
/// for a name that all its values give up for the same `to`: then no reader needs to know which value it sees, and
/// what hid what still does (R-3). A path `from.x` is renamed as a read of the value, so a library must not bear the name
/// in the function yet: `fragment.paste` renames before the fragment comes in. A read that reaches no value of the name
/// (an error of `check`) is renamed too, and stays an error.
pub(crate) fn rename_everywhere(edit: &mut Edit, judge: &dyn Judge, from: Name, to: Name) -> Result<(), EditError> {
    rename_where_read(edit, judge, (from, to), true, |_| true)?;
    let function = edit.body_function_mut()?;
    for loc in scope::all(function) {
        let Some(statement) = scope::statement_mut(function, &loc) else { continue };
        if let StatementKind::Binding { targets, .. } = &mut statement.kind {
            for target in targets.iter_mut() {
                if let Target::Name(_, name) = target
                    && *name == from
                {
                    *name = to;
                }
            }
        }
        for sub in 0..scope::subs(statement).len() {
            rename_head(statement, sub, from, to);
        }
    }
    rename_in_layout(edit, from, to, false);
    Ok(())
}

/// The name `from` that the head of the body `sub` of `statement` binds becomes `to`: in the patterns of an arm, or in the
/// clauses of a loop and the `next` lines of its body.
fn rename_head(statement: &mut Statement, sub: usize, from: Name, to: Name) {
    let StatementKind::Binding { value, .. } = &mut statement.kind else { return };
    let retarget = |name: &mut Name| {
        if *name == from {
            *name = to;
        }
    };
    let (clauses, body) = match value {
        Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
            let Some(arm) = value.arms_mut().get_mut(sub) else { return };
            for pattern in std::iter::once(&mut arm.pattern).chain(arm.others.iter_mut()) {
                match pattern {
                    Pattern::Variant { bindings, .. } => bindings.iter_mut().for_each(|binding| retarget(&mut binding.name)),
                    Pattern::Wildcard { binding, .. }
                    | Pattern::Category { binding, .. }
                    | Pattern::Code { binding, .. }
                    | Pattern::Source { binding, .. } => {
                        binding.iter_mut().for_each(|binding| retarget(&mut binding.name));
                    }
                    Pattern::Literal(_) | Pattern::Range { .. } | Pattern::Ok { .. } | Pattern::Timeout { .. } => {}
                }
            }
            return;
        }
        Rhs::For(each) => (&mut each.clauses, &mut each.body),
        Rhs::Loop(repeat) => (&mut repeat.clauses, &mut repeat.body),
        Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => return,
    };
    for clause in clauses.iter_mut() {
        match &mut clause.kind {
            ClauseKind::In(each) => retarget(&mut each.name),
            ClauseKind::Carry(carry) => retarget(&mut carry.name),
        }
    }
    for line in &mut body.statements {
        if let StatementKind::Binding { targets, .. } = &mut line.kind {
            for target in targets.iter_mut() {
                if let Target::Next(_, name) = target {
                    retarget(name);
                }
            }
        }
    }
}

/// The entries of `layout` follow a rename (spec 11): the `node` line, and the `wire` lines that start or end there; of a
/// label when `is_label`, of a value otherwise.
pub(crate) fn rename_in_layout(edit: &mut Edit, from: Name, to: Name, is_label: bool) {
    rename_ends(edit, (from, to), is_label, |_| Ends { starts: true, ends: true });
}

/// The ends of an entry of `layout` that name one value: where its wire starts, and the node or the output where it ends. The node of a
/// `node` or `frame … size` entry is its end.
#[derive(Clone, Copy, Default)]
pub(crate) struct Ends {
    pub starts: bool,
    pub ends: bool,
}

/// [`rename_in_layout`], where `renamed` says which ends of an entry follow.
pub(crate) fn rename_ends(edit: &mut Edit, (from, to): (Name, Name), is_label: bool, renamed: impl Fn(Id) -> Ends) {
    let Some(layout) = &mut edit.file.layout else { return };
    for item in &mut layout.items {
        let Ends { starts, ends } = renamed(item.id);
        match &mut item.kind {
            // The terminals of the frame are renamed with the signature (`signature.rename`), a notch and an output of a structure once the
            // command is done (`notches::follow`).
            LayoutKind::Frame { node: None, .. }
            | LayoutKind::Terminal { .. }
            | LayoutKind::Notch { .. }
            | LayoutKind::Output { .. }
            | LayoutKind::Element { .. }
            | LayoutKind::Container { .. } => {}
            LayoutKind::Frame { node: Some(node), .. } | LayoutKind::Node { node, .. } => {
                if ends && node.is_label == is_label && node.name == from {
                    node.name = to;
                }
            }
            LayoutKind::Wire { from: start, to: end, .. } => {
                if starts && start.node.is_label == is_label && start.node.name == from {
                    start.node.name = to;
                }
                if ends && end.node.is_label == is_label && end.node.name == from {
                    end.node.name = to;
                }
            }
            LayoutKind::OpenWire { from: start, .. } => {
                if starts && !is_label && *start == from {
                    *start = to;
                }
            }
        }
    }
}

/// Whether a text writes `name` as a whole name, anywhere, a comment included: what a file that does not parse, or that the
/// check did not read, may use (commands.md 6.7). The two are compared normalized, as names are (R-20).
pub fn writes_name(text: &str, name: &str) -> bool {
    let (text, name) = (labcraft_types::normalize(text), labcraft_types::normalize(name));
    if name.is_empty() {
        return false;
    }
    text.match_indices(name.as_ref()).any(|(at, found)| {
        let before = text.get(..at).and_then(|before| before.chars().next_back());
        let after = text.get(at + found.len()..).and_then(|after| after.chars().next());
        !before.into_iter().chain(after).any(labcraft_format::is_name_char)
    })
}
