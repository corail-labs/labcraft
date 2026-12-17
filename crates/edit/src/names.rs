//! The names that the editor gives (visual notation N-14) and the renames that follow the gestures (2.4): a value renamed
//! is renamed in its line, in every reader that sees it, and in `layout`.

use std::collections::{BTreeSet, HashMap, HashSet};

use labcraft_format::is_name;
use labcraft_graph::{Arg, ClauseKind, Function, LayoutKind, OrderRef, Pattern, Rhs, Statement, StatementKind, Target, Terminal};
use labcraft_types::Name;

use crate::model::Edit;
use crate::places::{rename_read, slots};
use crate::scope::{self, Bound, Value};
use crate::{Callable, EditError, Kind};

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

/// `base`, or `base2`, `base3`… the first that is free (N-14); a base that ends in a digit takes `_` before its number,
/// `e2_2`, so that the number reads apart, and a base already numbered so goes on with its number, `e2_2` gives `e2_3`
/// (decisions of the owner, 2026-11-18).
pub(crate) fn fresh(base: &str, taken: &BTreeSet<String>) -> String {
    if !taken.contains(base) {
        return base.to_owned();
    }
    // `e2_2`: the stem `e2`, numbered from 3.
    let numbered = base.rsplit_once('_').and_then(|(stem, number)| {
        let digits = !number.is_empty() && number.bytes().all(|byte| byte.is_ascii_digit()) && !number.starts_with('0');
        let n = number.parse::<u64>().ok().filter(|n| digits && *n >= 2)?;
        stem.ends_with(|c: char| c.is_ascii_digit()).then_some((stem, n + 1))
    });
    let (stem, first) = numbered.unwrap_or((base, 2));
    let gap = if stem.ends_with(|c: char| c.is_ascii_digit()) { "_" } else { "" };
    (first..).map(|n| format!("{stem}{gap}{n}")).find(|name| !taken.contains(name)).unwrap_or_else(|| base.to_owned())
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
        Kind::Function if output == SAYS_NOTHING => {
            let function = call.rsplit('.').next().unwrap_or(call);
            let library_is_core = call.split('.').next() == Some("core");
            let from_table = RESULTS.iter().find(|(name, _)| library_is_core && *name == function).map(|(_, given)| (*given).to_owned());
            Some(from_table.unwrap_or_else(|| function.to_owned()))
        }
        Kind::Function => Some(output.clone()),
    }
}

/// Renames a value bound by a line: the target, every reader that sees it, and the entries of `layout` that name it.
pub(crate) fn rename(edit: &mut Edit, value: &Value, to: Name) -> Result<(), EditError> {
    let Bound::Line(loc, target) = &value.bound else {
        return Err(EditError::internal("only a value of a line is renamed"));
    };
    let from = value.name;
    let function = edit.body_function()?.clone();
    // The output of an input of its name (R-2): reading the name reads the input, so no reader follows the rename.
    let output_of_an_input = scope::binds_the_output_of_an_input(&function, value);
    let sees = |seen_in: &[scope::Step]| !output_of_an_input && scope::sees(&function, value, seen_in);
    let readers: Vec<(scope::Loc, crate::places::Slot)> = scope::all(&function)
        .into_iter()
        .flat_map(|reader| {
            let statement = scope::statement(&function, &reader).cloned();
            statement
                .map(|statement| {
                    slots(&statement, &reader)
                        .into_iter()
                        .filter(|(_, seen_in)| sees(seen_in))
                        .map(|(slot, _)| (reader.clone(), slot))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default()
        })
        .collect();
    let after_readers: Vec<scope::Loc> = scope::all(&function).into_iter().filter(|reader| sees(&reader.body)).collect();
    let target_function: &mut Function = edit.body_function_mut()?;
    if let Some(statement) = scope::statement_mut(target_function, loc)
        && let StatementKind::Binding { targets, .. } = &mut statement.kind
        && let Some(Target::Name(_, name)) = targets.get_mut(*target)
    {
        *name = to;
    }
    for (reader, slot) in readers {
        if let Some(operand) = scope::statement_mut(target_function, &reader).and_then(|statement| crate::places::operand_mut(statement, slot)) {
            rename_read(operand, from, to);
        }
    }
    // An `events` whose frame sees the value names it by the source of an arm (spec 6.5), which no operand holds.
    for reader in after_readers {
        let Some(statement) = scope::statement_mut(target_function, &reader) else { continue };
        rename_sources(statement, from, to);
        if let Some(args) = crate::places::args_mut(statement) {
            rename_after(args, from, to);
        }
    }
    let still_named = scope::values(edit.body_function()?).iter().any(|other| other.name == from);
    if !still_named {
        rename_in_layout(edit, from, to, false);
    }
    Ok(())
}

/// Renames the values named `from` that the bodies of `to` bind, by a line or at their head (a pattern, an `in` clause, a
/// carry), each to its own name, in one walk of the function: what binds them, their readers, the routes of the wires to
/// those, and the input of a loop that a clause names. The values of that name in the other bodies keep it.
pub(crate) fn rename_in_bodies(edit: &mut Edit, from: Name, to: &HashMap<scope::BodyPath, Name>) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    let binders: HashSet<scope::BodyPath> =
        scope::values(&function).into_iter().filter(|value| value.name == from).map(|value| value.seen_in).collect();
    // The value that a reader in the body `reader` sees, the nearest (R-3): its new name, none when it keeps it.
    let seen = |reader: &[scope::Step]| -> Option<Option<Name>> {
        let path = (0..=reader.len()).rev().filter_map(|depth| reader.get(..depth)).find(|path| binders.contains(*path))?;
        Some(to.get(path).copied())
    };
    // A `next`, a `collect` and an `until` have no node: their wires end at their loop (spec 11).
    let node_of = |loc: &scope::Loc, statement: &Statement| {
        crate::wire::statement_node(statement).or_else(|| {
            let (last, body) = loc.body.split_last().filter(|_| crate::fragment::loop_only(statement))?;
            crate::wire::statement_node(scope::statement(&function, &scope::Loc { body: body.to_vec(), index: last.stmt })?)
        })
    };
    // By node, the names that its readers now read: an entry that can name two of these wires stays as it is.
    let mut reached: HashMap<(Name, bool), HashSet<Option<Name>>> = HashMap::new();
    let mut holders: HashMap<(Name, bool), Name> = HashMap::new();
    let target = edit.body_function_mut()?;
    for loc in scope::all(&function) {
        let Some(before) = scope::statement(&function, &loc) else { continue };
        let Some(statement) = scope::statement_mut(target, &loc) else { continue };
        let node = node_of(&loc, before);
        let mut reads = |now: Option<Name>| {
            if let Some(node) = node {
                reached.entry(node).or_default().insert(now);
            }
        };
        for (slot, seen_in) in slots(before, &loc) {
            if !crate::places::operand(before, slot).is_some_and(|operand| crate::places::reads(operand, from)) {
                continue;
            }
            let Some(now) = seen(&seen_in) else { continue };
            reads(now);
            if let Some(to) = now
                && let Some(operand) = crate::places::operand_mut(statement, slot)
            {
                rename_read(operand, from, to);
            }
        }
        // The `after:` of a call and the source of an arm are read in the body of the statement (spec 6.5).
        if crate::delete::after_reads(before, from, false) || crate::delete::sources(before).iter().any(|(_, source)| *source == from) {
            let now = seen(&loc.body).flatten();
            reads(now);
            if let Some(to) = now {
                if let Some(args) = crate::places::args_mut(statement) {
                    rename_after(args, from, to);
                }
                rename_sources(statement, from, to);
            }
        }
        let StatementKind::Binding { value, .. } = &before.kind else { continue };
        let bodies = match value {
            Rhs::For(_) | Rhs::Loop(_) => 1,
            _ => value.arms().len(),
        };
        for sub in 0..bodies {
            if let Some(to) = to.get(&loc.sub(sub)) {
                rename_head(statement, sub, from, *to);
                if let Some(node) = node.filter(|_| matches!(value, Rhs::For(_) | Rhs::Loop(_))) {
                    holders.insert(node, *to);
                }
            }
        }
        if let Some(to) = to.get(&loc.body)
            && let StatementKind::Binding { targets, .. } = &mut statement.kind
        {
            for target in targets.iter_mut() {
                if let Target::Name(_, name) = target
                    && *name == from
                {
                    *name = *to;
                }
            }
        }
    }
    for item in edit.file.layout.iter_mut().flat_map(|layout| &mut layout.items) {
        let LayoutKind::Wire { from: start, to: end, .. } = &mut item.kind else { continue };
        let node = (end.node.name, end.node.is_label);
        if !start.node.is_label
            && start.node.name == from
            && let Some(names) = reached.get(&node).filter(|names| names.len() == 1)
            && let Some(Some(to)) = names.iter().next()
        {
            start.node.name = *to;
        }
        if let Some(to) = holders.get(&node)
            && end.terminal == Some(Terminal::Name(from))
        {
            end.terminal = Some(Terminal::Name(*to));
        }
    }
    Ok(())
}

/// The arms of an `events` whose source is `from` wait on `to` (spec 6.5): a notifier that `rename` renames, or an element
/// that `panel.rename` renames. A source of one segment only.
pub(crate) fn rename_sources(statement: &mut Statement, from: Name, to: Name) {
    let StatementKind::Binding { value: Rhs::Events(events), .. } = &mut statement.kind else { return };
    for arm in &mut events.arms {
        if let Pattern::Source { source, .. } = &mut arm.pattern
            && source.first == from
            && source.rest.is_empty()
        {
            source.first = to;
        }
    }
}

/// The `after:` of a call that wait for the value `from` wait for `to`.
fn rename_after(args: &mut [Arg], from: Name, to: Name) {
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
/// and its `next` lines), with every reader of that name and the entries of `layout`, in one walk of the function. Only
/// for a name that all its values give up for the same `to`: then no reader needs to know which value it sees, and
/// what hid what still does (R-3). A path `from.x` is renamed as a read of the value, so a library must not bear the name
/// in the function yet: `fragment.paste` renames before the fragment comes in. A read that reaches no value of the name
/// (an error of `check`) is renamed too, and stays an error.
pub(crate) fn rename_everywhere(edit: &mut Edit, from: Name, to: Name) -> Result<(), EditError> {
    let function = edit.body_function_mut()?;
    for loc in scope::all(function) {
        let Some(statement) = scope::statement_mut(function, &loc) else { continue };
        let read: Vec<crate::places::Slot> = slots(statement, &loc).into_iter().map(|(slot, _)| slot).collect();
        for slot in read {
            if let Some(operand) = crate::places::operand_mut(statement, slot) {
                rename_read(operand, from, to);
            }
        }
        if let Some(args) = crate::places::args_mut(statement) {
            rename_after(args, from, to);
        }
        rename_sources(statement, from, to);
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
    let Some(layout) = &mut edit.file.layout else { return };
    for item in &mut layout.items {
        match &mut item.kind {
            // The terminals of the frame are renamed with the signature (`signature.rename`).
            LayoutKind::Frame { node: None, .. } | LayoutKind::Terminal { .. } | LayoutKind::Element { .. } | LayoutKind::Container { .. } => {}
            LayoutKind::Frame { node: Some(node), .. } | LayoutKind::Node { node, .. } => {
                if node.is_label == is_label && node.name == from {
                    node.name = to;
                }
            }
            LayoutKind::Wire { from: start, to: end, .. } => {
                if start.node.is_label == is_label && start.node.name == from {
                    start.node.name = to;
                }
                if end.node.is_label == is_label && end.node.name == from {
                    end.node.name = to;
                }
            }
            LayoutKind::OpenWire { from: start, .. } => {
                if !is_label && *start == from {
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::fresh;

    /// N-14, written by hand: `b` gives `b2`, `e2` gives `e2_2`, and `e2_2` goes on to `e2_3`.
    #[test]
    fn a_name_numbered_after_a_digit_goes_on_with_its_number() {
        let taken: BTreeSet<String> = ["b", "b2", "e2", "e2_2", "x_2"].iter().map(|name| (*name).to_owned()).collect();
        assert_eq!(fresh("b", &taken), "b3");
        assert_eq!(fresh("e2", &taken), "e2_3");
        assert_eq!(fresh("e2_2", &taken), "e2_3");
        assert_eq!(fresh("x_2", &taken), "x_2_2");
        assert_eq!(fresh("free", &taken), "free");
    }
}
