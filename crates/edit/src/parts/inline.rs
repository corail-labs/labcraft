//! `structure.inline_carry` (#808): the way back of "Make it a carry" (#785). A carry of a loop gives way to its initial
//! value, which what read the carry in the body reads.

use std::collections::{BTreeSet, HashMap, HashSet};

use labcraft_check::{NoNotch, carry_is_no_notch};
use labcraft_graph::{ClauseKind, Id, LayoutKind, NodeRef, Operand, OrderRef, Path, Rhs, Statement, StatementKind, Target, Terminal, TerminalRef};
use labcraft_types::Name;

use super::{carry_param, clauses_of, follow_name, line_name_at, put_back, remove_target, structure_at, take_values_out};
use crate::delete::{Reader, forget_in_layout, label_readers, readers, take_out};
use crate::fragment::{Asked, of_these_wires, one_per_wire};
use crate::model::Edit;
use crate::names::{fresh, rename_after, rename_sources, taken_for_a_value};
use crate::places::{Slot, args_mut, operand_mut, reads, rename_read, slots};
use crate::scope::{self, Bound, Loc, Value};
use crate::{EditError, Edited, Judge};

/// `structure.inline_carry`: what read the carry `carry` in the body of the loop, in the structures it holds too, reads its
/// initial value; a constant becomes a line before the loop, named as the carry was or the first free name (N-14), which
/// they read (decisions of the owner, 2026-12-21). The carry and its `next` go: a node that binds `next x` itself binds a
/// value named after the carry. Its output goes, and what read it outside is left as `structure.remove_part` leaves it,
/// never wired to the initial value.
pub(crate) fn inline_carry(edit: &mut Edit, judge: &dyn Judge, structure: &str, carry: &str, edited: &mut Edited) -> Result<(), EditError> {
    let (loc, statement) = structure_at(edit, structure)?;
    let mut held = statement.clone();
    let (clauses, _, _) = clauses_of(&mut held, structure)?;
    let (rank, name) = carry_param(edit, &statement, structure, carry)?;
    let Some((initial, typed, comments)) = clauses.iter().find_map(|clause| match &clause.kind {
        ClauseKind::Carry(found) if found.name == name => Some((found.value.clone(), found.ty.is_some(), clause.comments.clone())),
        _ => None,
    }) else {
        return Err(EditError::internal("a carry that went"));
    };
    let function = edit.body_function()?.clone();
    let shown = crate::cut(edit.text(name));
    let outer = match &initial {
        Operand::Hole(_) => {
            return Err(EditError::invalid("carry", carry_is_no_notch(&shown, NoNotch::Hole)));
        }
        Operand::Path(path) if is_a_value(&function, path.first, &loc) => Some(path.clone()),
        // A named constant has no type of its own (spec 5.1): the readers could take another, `core.div` divide
        // integers (decision of the owner, 2026-12-21).
        _ if typed => return Err(EditError::invalid("carry", carry_is_no_notch(&shown, NoNotch::Typed))),
        _ => None,
    };
    let is_the_carry = |value: &Value| value.name == name && matches!(&value.bound, Bound::Head(at, _) if *at == loc);
    let found =
        scope::values(&function).into_iter().find(is_the_carry).map(|carried| readers(edit, judge, &function, &carried, &[])).unwrap_or_default();
    if let Some(path) = &outer {
        refuse_hidden(edit, &function, &loc, &found, path, name, &is_the_carry)?;
    }
    let before = line_name_at(edit, &loc);
    let holder = crate::wire::statement_node(&statement);
    let body = loc.sub(0);
    let (mut inside, mut structures) = (HashSet::new(), HashSet::new());
    for at in scope::all(&function).into_iter().filter(|at| at.body.starts_with(&body)) {
        let Some(statement) = scope::statement(&function, &at) else { continue };
        if let Some(node) = crate::wire::statement_node(statement) {
            inside.insert(node);
            if !scope::subs(statement).is_empty() {
                structures.insert(node);
            }
        }
    }
    let outer_name = outer.as_ref().map(|path| path.first);
    let (mut first, mut round) = (HashSet::new(), HashSet::new());
    if let Some(holder) = holder {
        let lines = scope::subs(&statement).into_iter().flat_map(|(body, _)| &body.statements);
        let given = lines.filter(|line| is_its_next(line, name)).flat_map(crate::wire::deep_reads).collect();
        first = entries_into(edit, judge, (statement.id, holder), name, outer_name.into_iter().collect())?;
        round = entries_into(edit, judge, (statement.id, holder), name, given)?;
    }
    // The output: what reads it outside loses it.
    let output: Vec<Value> =
        scope::values(&function).into_iter().filter(|value| matches!(&value.bound, Bound::Line(at, i) if *at == loc && *i == rank)).collect();
    take_values_out(edit, judge, &output, &[], "carry")?;
    let mut gone: HashSet<Name> = output.iter().map(|value| value.name).collect();
    gone.insert(name);
    // The carry and its output; the places of the lines of the body hold.
    let mut now = scope::statement(edit.body_function()?, &loc).cloned().ok_or_else(|| EditError::internal("a loop that went"))?;
    let (clauses, _, _) = clauses_of(&mut now, structure)?;
    clauses.retain(|clause| !matches!(&clause.kind, ClauseKind::Carry(found) if found.name == name));
    remove_target(edit, &mut now, rank)?;
    // No comment is lost (spec 5.2): those of a carry that leaves no line go before the loop.
    if outer.is_some() {
        now.comments.before = now.comments.before.iter().chain(comments.before.iter()).cloned().collect();
        if now.comments.line.is_none() {
            now.comments.line = comments.line.clone();
        }
    }
    put_back(edit, &loc, now)?;
    // What its readers read now: the outer value, or the line of the constant.
    let mut names = taken_for_a_value(edit, judge);
    let (read, line) = match &outer {
        Some(path) => (path.clone(), None),
        None => {
            let line = edit.intern(&fresh(edit.text(name), &names));
            names.insert(edit.text(line).to_owned());
            (Path { id: edit.id(), first: line, rest: Box::new([]) }, Some(line))
        }
    };
    if read.first != name || !read.rest.is_empty() {
        read_instead(edit, &found, name, &read)?;
    }
    let (mut moved, mut entering) = (HashSet::new(), HashSet::new());
    if let Some(holder) = holder {
        let outputs = output.iter().map(|value| value.name).collect();
        (moved, entering) = Routes { holder, name, outer: outer_name, now: read.first, inside, structures, outputs, first, round }.follow(edit);
    }
    follow_name(edit, &loc, before)?;
    // After the loop has its new name: a node of the `next` may take the old one.
    drop_next(edit, judge, &loc, name, &mut names, &mut gone)?;
    if let Some((line_name, _)) = line_name_at(edit, &loc) {
        gone.remove(&line_name);
    }
    if let Some(line) = line {
        let constant = Statement {
            id: edit.id(),
            comments,
            label: None,
            kind: StatementKind::Binding { targets: Box::new([Target::Name(edit.id(), line)]), value: Rhs::Operand(initial) },
        };
        let body = scope::body_mut(edit.body_function_mut()?, &loc.body).ok_or_else(|| EditError::internal("a body that went"))?;
        body.statements.insert(loc.index.min(body.statements.len()), constant);
        edited.names.insert("value", edit.text(line).to_owned());
    }
    forget_in_layout(edit, &gone)?;
    // A notch that `layout` places brings its value in too: its entry names the loop as the loop is named now.
    crate::notches::follow(edit)?;
    // The value read now can have a second name, by which another entry names the same wire.
    one_per_wire(edit, judge, &moved, &entering)
}

/// Whether the line only gives the carry `name` its next value, `next x = v`: it goes with the carry.
fn is_its_next(line: &Statement, name: Name) -> bool {
    matches!(&line.kind, StatementKind::Binding { targets, value: Rhs::Operand(_) }
        if matches!(&**targets, [Target::Next(_, found)] if *found == name))
}

/// The entries of `layout` that designate the wire from one of `values` to the input of the carry `name` of the loop `holder`, whose line is `id`:
/// also one that writes another name of the value, or no input when the value has no other wire to the loop (spec 11).
fn entries_into(
    edit: &Edit,
    judge: &dyn Judge,
    (id, holder): (Id, (Name, bool)),
    name: Name,
    values: HashSet<Name>,
) -> Result<HashSet<Id>, EditError> {
    let end = |(name, is_label), terminal| TerminalRef { id, node: NodeRef { id, is_label, name }, terminal };
    let to = end(holder, Some(Terminal::Name(name)));
    let asked: Vec<Asked> = values.into_iter().map(|value| Asked { from: end((value, false), None), to, node: None }).collect();
    of_these_wires(edit, judge, &asked)
}

/// Whether `name`, read by a clause of the loop at `loc`, is a value: one that the frame of the loop sees, or an output
/// of the function that no line gives yet. Otherwise the path names a type or a library (`State.Init`): a constant.
fn is_a_value(function: &labcraft_graph::Function, name: Name, loc: &Loc) -> bool {
    scope::values(function).iter().any(|value| value.name == name && scope::sees(function, value, &loc.body))
        || function.signature.outputs.iter().any(|output| output.name == name)
}

/// The bodies that the readers `found` see from, as [`seen_from`] gives that of one: the slots of each statement are listed once.
pub(crate) fn bodies_of(function: &labcraft_graph::Function, found: &[Reader]) -> HashSet<scope::BodyPath> {
    let mut known: HashMap<&Loc, HashMap<Slot, scope::BodyPath>> = HashMap::new();
    let mut body_of = |reader| match reader {
        &Reader::Slot(ref at, slot) => {
            let listed = known.entry(at).or_insert_with(|| {
                let statement = scope::statement(function, at);
                statement.map(|statement| slots(statement, at).into_iter().collect()).unwrap_or_default()
            });
            listed.get(&slot).unwrap_or(&at.body).clone()
        }
        Reader::After(at) | Reader::Source(at, _) => at.body.clone(),
    };
    found.iter().map(&mut body_of).collect()
}

/// The body that a reader sees from: that of its statement, or for a `yield` that of its arm.
fn seen_from(function: &labcraft_graph::Function, reader: &Reader) -> Vec<scope::Step> {
    match reader {
        Reader::Slot(at, slot) => scope::statement(function, at)
            .and_then(|statement| slots(statement, at).into_iter().find(|(found, _)| found == slot))
            .map_or_else(|| at.body.clone(), |(_, seen)| seen),
        Reader::After(at) | Reader::Source(at, _) => at.body.clone(),
    }
}

/// `params.invalid` when a reader of the carry stands where a value of the body, or of a structure in it, has the name
/// that the initial value is read by (R-3): it would read that one.
fn refuse_hidden(
    edit: &Edit,
    function: &labcraft_graph::Function,
    loc: &Loc,
    found: &[Reader],
    path: &Path,
    name: Name,
    is_the_carry: &dyn Fn(&Value) -> bool,
) -> Result<(), EditError> {
    let body = loc.sub(0);
    let hiding: Vec<Value> = scope::values(function)
        .into_iter()
        .filter(|value| value.name == path.first && value.seen_in.starts_with(&body) && !is_the_carry(value))
        .collect();
    let hidden = found.iter().any(|reader| {
        let seen = seen_from(function, reader);
        hiding.iter().any(|value| scope::sees(function, value, &seen))
    });
    if !hidden {
        return Ok(());
    }
    let outer = crate::cut(edit.text(path.first));
    Err(EditError::invalid("carry", carry_is_no_notch(&crate::cut(edit.text(name)), NoNotch::Hidden(&outer))))
}

/// Each reader `found` of the value `name`, a carry or a hole, reads `to` instead: `acc` becomes `k`, or `step.low`, and `acc.margin` `step.low.margin`.
pub(crate) fn read_instead(edit: &mut Edit, found: &[Reader], name: Name, to: &Path) -> Result<(), EditError> {
    let mut fits = true;
    let function = edit.body_function_mut()?;
    for reader in found {
        let Some(statement) = scope::statement_mut(function, reader.loc()) else { continue };
        match reader {
            Reader::Slot(_, slot) => {
                if let Some(operand) = operand_mut(statement, *slot) {
                    fits &= instead(operand, name, to);
                }
            }
            Reader::After(_) if to.rest.is_empty() => {
                if let Some(args) = args_mut(statement) {
                    rename_after(args, name, to.first);
                }
            }
            Reader::After(_) => {
                for arg in args_mut(statement).into_iter().flat_map(|args| args.iter_mut()) {
                    if let labcraft_graph::Arg::After { refs, .. } = arg {
                        for reference in refs.iter_mut() {
                            if let OrderRef::Value(operand) = reference {
                                fits &= instead(operand, name, to);
                            }
                        }
                    }
                }
            }
            Reader::Source(..) if to.rest.is_empty() => rename_sources(statement, name, to.first),
            Reader::Source(..) => fits = false,
        }
    }
    if fits {
        return Ok(());
    }
    let shown: Vec<&str> = std::iter::once(to.first).chain(to.rest.iter().copied()).map(|segment| edit.text(segment)).collect();
    Err(EditError::invalid(
        "carry",
        format!(
            "`{}` is read where only a name goes (alone in brackets, the source of an arm): `{}` cannot stand there",
            crate::cut(edit.text(name)),
            crate::cut(&shown.join("."))
        ),
    ))
}

/// Makes the operand read `to` where it reads `from`. False where only a name goes (alone in brackets) and `to` is a
/// path of several segments.
fn instead(operand: &mut Operand, from: Name, to: &Path) -> bool {
    match operand {
        Operand::Path(path) if path.first == from => {
            path.first = to.first;
            path.rest = to.rest.iter().chain(path.rest.iter()).copied().collect();
            true
        }
        // Each element, though one does not fit: the edit is refused whole.
        Operand::Array(_, values) => {
            let mut fits = true;
            for value in values {
                fits &= instead(value, from, to);
            }
            fits
        }
        _ if to.rest.is_empty() => {
            rename_read(operand, from, to.first);
            true
        }
        _ => !reads(operand, from),
    }
}

/// The `next` of the carry `name` of the loop at `loc` goes: a line `next x = v`, with its label, which the `after:` that
/// name it lose (R-15); a node that binds `next x` binds a value named after the carry (N-14), a name that is neither in
/// `names` nor written in the body.
fn drop_next(
    edit: &mut Edit,
    judge: &dyn Judge,
    loc: &Loc,
    name: Name,
    names: &mut BTreeSet<String>,
    gone: &mut HashSet<Name>,
) -> Result<(), EditError> {
    let body_path = loc.sub(0);
    let lines = scope::body(edit.body_function()?, &body_path).map(|body| body.statements.clone()).unwrap_or_default();
    // A unit, a category or an element that stays would wait for a line of its name (spec 5.2).
    names.extend(lines.iter().flat_map(crate::wire::deep_reads).map(|read| edit.text(read).to_owned()));
    let mut dropped = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        let StatementKind::Binding { targets, .. } = &line.kind else { continue };
        if !targets.iter().any(|target| matches!(target, Target::Next(_, found) if *found == name)) {
            continue;
        }
        if is_its_next(line, name) {
            dropped.push(index);
            if let Some(label) = line.label {
                let found = label_readers(edit.body_function()?, label.name);
                take_out(edit, judge, label.name, true, &found)?;
                gone.insert(label.name);
            }
            continue;
        }
        let named = edit.intern(&fresh(edit.text(name), names));
        names.insert(edit.text(named).to_owned());
        // Its line may take that name as its first output: its entries of `layout` follow (spec 11).
        let at = Loc { body: body_path.clone(), index };
        let before = line_name_at(edit, &at);
        let function = edit.body_function_mut()?;
        if let Some(StatementKind::Binding { targets, .. }) = scope::statement_mut(function, &at).map(|statement| &mut statement.kind) {
            for target in targets.iter_mut() {
                if let Target::Next(id, found) = target
                    && *found == name
                {
                    *target = Target::Name(*id, named);
                }
            }
        }
        follow_name(edit, &at, before)?;
    }
    if let Some(body) = scope::body_mut(edit.body_function_mut()?, &body_path) {
        for index in dropped.into_iter().rev() {
            if index < body.statements.len() {
                body.statements.remove(index);
            }
        }
    }
    Ok(())
}

/// What the routes of `layout` (spec 11) of a carry given up for its initial value follow.
struct Routes {
    /// The loop, as `layout` names its node.
    holder: (Name, bool),
    /// The carry.
    name: Name,
    /// Its initial value, when that is an outer value.
    outer: Option<Name>,
    /// What its readers read now.
    now: Name,
    /// The nodes of the body of the loop and of the structures in it, and among them the structures.
    inside: HashSet<(Name, bool)>,
    structures: HashSet<(Name, bool)>,
    /// The output of the carry, which goes.
    outputs: HashSet<Name>,
    /// The entries of the wire of its initial value, and those of the wires to its `next` ([`entries_into`]).
    first: HashSet<Id>,
    round: HashSet<Id>,
}

impl Routes {
    /// The wire of the initial value, an outer value, is now the one by which that value enters the loop, named after it,
    /// its route kept; the wires to the `next` go, and so do those from the output to its readers outside, which lost it.
    /// The wires inside, from the carry to the nodes of the body and to the loop itself (an `until`, a `collect`), are
    /// those of the value read now, into a structure of the body by the name of that value. An entry that would say what
    /// another entry says already goes: one entry per wire (`LC5007`). Gives the entries renamed, by their ids, and among them those of the
    /// initial value, which may enter the loop no more.
    fn follow(&self, edit: &mut Edit) -> (HashSet<Id>, HashSet<Id>) {
        let Some(layout) = &mut edit.file.layout else { return (HashSet::new(), HashSet::new()) };
        let node_of = |node: &labcraft_graph::NodeRef| (node.name, node.is_label);
        let (mut moved, mut dropped, mut entering) = (HashSet::new(), HashSet::new(), HashSet::new());
        for (index, item) in layout.items.iter_mut().enumerate() {
            // An open wire of the carry is one of the value read now; one of the output goes with it (spec 11).
            if let LayoutKind::OpenWire { from, .. } = &mut item.kind {
                if *from == self.name {
                    *from = self.now;
                } else if self.outputs.contains(from) {
                    dropped.insert(index);
                }
                continue;
            }
            let LayoutKind::Wire { from, to, .. } = &mut item.kind else { continue };
            let (start, end) = (node_of(&from.node), node_of(&to.node));
            let at_holder = end == self.holder;
            let names_the_carry = at_holder && to.terminal == Some(Terminal::Name(self.name));
            // One that writes no input is left to [`crate::keep`], which knows the wire by its value.
            if names_the_carry && (self.first.contains(&item.id) || self.outer.is_some_and(|outer| start == (outer, false))) {
                to.terminal = Some(Terminal::Name(from.node.name));
                moved.insert(index);
                entering.insert(item.id);
                continue;
            }
            let gone = names_the_carry
                || self.round.contains(&item.id)
                || self.outputs.contains(&start.0) && !start.1 && !at_holder && !self.inside.contains(&end);
            if gone {
                dropped.insert(index);
                continue;
            }
            if start == (self.name, false) && (self.inside.contains(&end) || at_holder && to.terminal.is_none()) && self.now != self.name {
                from.node.name = self.now;
                if self.structures.contains(&end) && to.terminal == Some(Terminal::Name(self.name)) {
                    to.terminal = Some(Terminal::Name(self.now));
                }
                moved.insert(index);
            }
        }
        let key = |item: &labcraft_graph::LayoutItem| match &item.kind {
            LayoutKind::Wire { from, to, .. } => Some((node_of(&from.node), node_of(&to.node), to.terminal)),
            _ => None,
        };
        let untouched = |index: &usize| !moved.contains(index) && !dropped.contains(index);
        let mut seen: HashSet<_> = layout.items.iter().enumerate().filter(|(index, _)| untouched(index)).filter_map(|(_, item)| key(item)).collect();
        let renamed = layout.items.iter().enumerate().filter(|(index, _)| moved.contains(index)).map(|(_, item)| item.id).collect();
        let mut index = 0;
        layout.items.retain(|item| {
            let kept = !dropped.contains(&index) && (!moved.contains(&index) || key(item).is_none_or(|found| seen.insert(found)));
            index += 1;
            kept
        });
        (renamed, entering)
    }
}
