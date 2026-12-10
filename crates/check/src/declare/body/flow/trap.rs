//! The carry trap (spec 6.3, #14, `LC4107`): in the body of a loop, a carry holds the value it had when the iteration started,
//! not the one given to its `next`. When that `next` is computed from the carry itself (`next c = core.add(c, 1)`), an `until`
//! that reads the carry by a path that shares no node with the path from that carry to its `next` stops one iteration later
//! than its author expects.
//!
//! No warning when the value given to `next` does not depend on the carry: the "previous value" of `next prev = x`, read to
//! find an edge, is what its author means (decision of the owner, 2026-12-08). Nor when the path passes through a value given
//! to a `next` of any carry of the loop (2026-12-07): the `until` then reads a value of the next iteration, as `landed` reads
//! `ny`, the `next y` of `projectile`.
//!
//! The values that each structure reads from outside are found once per function, each counted on the frames it crosses, as
//! the values passed in are (`LC4007` bounds them); then one walk of each loop body per carry: back from its `next` to the
//! nodes that make that value, and forward from the carry, through every node but those and through no value given to a
//! `next`. A structure in the body is one node, whatever its arms yield; a new name (`x = y`) is no node. Every step is taken
//! from the work allowed to pass 5.

use std::collections::{HashMap, HashSet};

use labcraft_format::write_line;
use labcraft_graph::{Arg, Body, Clause, ClauseKind, Function, Id, Operand, Pattern, Rhs, Statement, StatementKind, Target as Line};
use labcraft_types::{Code, Diagnostic, Fix, Name, cut_text};

use super::{Flow, at, node_of};
use crate::resolved::{Meaning, Resolved};

/// The reader lines that a fix rewrites at most; past them, the fix names the new value only.
const MAX_FIX_LINES: usize = 16;

/// What a line of a loop body is to the walk.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// `x = y`: the value of `y`, under another name.
    Naming(Id),
    /// A node: what it reads makes what it gives.
    Node,
    /// A `match`, `handle`, `for` or `loop`: one node, whose text holds only its head.
    Structure,
    /// `collect` or `last`: what it reads leaves the loop.
    Gather,
    Until,
}

/// A line of the body, top level only: a structure in it counts once.
struct BodyLine<'a> {
    statement: &'a Statement,
    kind: Kind,
    /// The values it reads: each read of a plain line, or what a structure reads from outside it, each once.
    reads: Vec<Id>,
    /// The values it gives, by the id of their definition.
    gives: Vec<Id>,
    /// The carries whose `next` it gives.
    nexts: Vec<Id>,
}

/// A loop body, ready for the walks of its carries.
struct LoopBody<'a> {
    lines: Vec<BodyLine<'a>>,
    /// By value, the line that gives it.
    definer: HashMap<Id, usize>,
    /// By value, the lines that read it.
    readers: HashMap<Id, Vec<usize>>,
    /// By carry, the first line that gives its `next`: found once, not by a search of the body for each carry (#645).
    maker: HashMap<Id, usize>,
    until: Option<usize>,
}

fn value_read(operand: &Operand, resolved: &Resolved, out: &mut Vec<Id>) {
    match operand {
        Operand::Path(path) => {
            if let Meaning::Value(value) = resolved.of(path.id) {
                out.push(value);
            }
        }
        Operand::Array(_, values) => {
            for value in values {
                value_read(value, resolved, out);
            }
        }
        Operand::Bracket(id, _) => {
            if let Meaning::ArrayOfValue(value) = resolved.of(*id) {
                out.push(value);
            }
        }
        Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => {}
    }
}

/// What a line reads by itself: its operands, or the head of a structure (its selector, its clauses).
fn own_reads(statement: &Statement, resolved: &Resolved, out: &mut Vec<Id>) {
    match &statement.kind {
        StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => {
            for arg in &call.args {
                if let Arg::Value { value, .. } = arg {
                    value_read(value, resolved, out);
                }
            }
        }
        StatementKind::Gather(_, value) | StatementKind::Until(value) | StatementKind::Binding { value: Rhs::Operand(value), .. } => {
            value_read(value, resolved, out);
        }
        StatementKind::Binding { value: Rhs::Struct(literal), .. } => {
            for field in &literal.fields {
                value_read(&field.value, resolved, out);
            }
        }
        StatementKind::Binding { value: Rhs::Match(branching) | Rhs::Handle(branching), .. } => {
            value_read(&branching.selector, resolved, out);
        }
        // Its notifiers and the duration of its `timeout`.
        StatementKind::Binding { value: Rhs::Events(events), .. } => {
            for arm in &events.arms {
                match &arm.pattern {
                    Pattern::Source { source, .. } => {
                        if let Meaning::Value(value) = resolved.of(source.id) {
                            out.push(value);
                        }
                    }
                    Pattern::Timeout { duration, .. } => value_read(duration, resolved, out),
                    _ => {}
                }
            }
        }
        StatementKind::Binding { value: Rhs::For(structure), .. } => clauses_read(&structure.clauses, resolved, out),
        StatementKind::Binding { value: Rhs::Loop(structure), .. } => clauses_read(&structure.clauses, resolved, out),
    }
}

fn clauses_read(clauses: &[Clause], resolved: &Resolved, out: &mut Vec<Id>) {
    for clause in clauses {
        match &clause.kind {
            ClauseKind::In(clause) => {
                value_read(&clause.source, resolved, out);
                if let Some(end) = &clause.end {
                    value_read(end, resolved, out);
                }
            }
            ClauseKind::Carry(carry) => value_read(&carry.value, resolved, out),
        }
    }
}

/// The values that a line gives, by the id of their definition.
fn gives_of(statement: &Statement, resolved: &Resolved, out: &mut impl Extend<Id>) {
    let StatementKind::Binding { targets, .. } = &statement.kind else { return };
    for target in targets.iter() {
        if let Line::Name(id, _) = target {
            out.extend(Some(match resolved.of(*id) {
                Meaning::Value(output) => output,
                _ => *id,
            }));
        }
    }
}

fn is_structure(statement: &Statement) -> bool {
    matches!(&statement.kind, StatementKind::Binding { value: Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) | Rhs::For(_) | Rhs::Loop(_), .. })
}

/// What the structures of a function read from outside themselves, by the id of their statement, found once per function.
#[derive(Default)]
struct Outer {
    reads: HashMap<Id, Vec<Id>>,
    /// The items met, charged to the work allowed.
    cost: u64,
}

impl Outer {
    fn of(function: &Function, resolved: &Resolved) -> Self {
        let mut outer = Outer::default();
        outer.body(&function.body, resolved);
        outer
    }

    fn body(&mut self, body: &Body, resolved: &Resolved) {
        for statement in &body.statements {
            if is_structure(statement) {
                self.structure(statement, resolved);
            }
        }
    }

    /// The values a structure reads from outside it, each once: its head, and what the lines of its bodies read (a structure
    /// among them by what it reads from outside itself), less what it defines: its clauses and the bindings of its patterns,
    /// and what the lines of its bodies give.
    fn structure(&mut self, statement: &Statement, resolved: &Resolved) {
        let mut reads = Vec::new();
        own_reads(statement, resolved, &mut reads);
        let mut defined: HashSet<Id> = HashSet::new();
        let mut bodies: Vec<&Body> = Vec::new();
        let mut yields: Vec<&Operand> = Vec::new();
        match &statement.kind {
            StatementKind::Binding { value: value @ (Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_)), .. } => {
                for arm in value.arms() {
                    defined.extend(arm.pattern.bindings().iter().map(|binding| binding.id));
                    bodies.push(&arm.body);
                    yields.extend(&arm.yields.values);
                }
            }
            StatementKind::Binding { value: Rhs::For(structure), .. } => {
                defined.extend(structure.clauses.iter().map(clause_id));
                bodies.push(&structure.body);
            }
            StatementKind::Binding { value: Rhs::Loop(structure), .. } => {
                defined.extend(structure.clauses.iter().map(clause_id));
                bodies.push(&structure.body);
            }
            _ => return,
        }
        let mut inner = Vec::new();
        for body in &bodies {
            for line in &body.statements {
                gives_of(line, resolved, &mut defined);
                if is_structure(line) {
                    self.structure(line, resolved);
                    inner.extend(self.reads.get(&line.id).into_iter().flatten().copied());
                } else {
                    own_reads(line, resolved, &mut inner);
                }
            }
        }
        for value in yields {
            value_read(value, resolved, &mut inner);
        }
        reads.extend(inner.into_iter().filter(|value| !defined.contains(value)));
        let mut seen = HashSet::with_capacity(reads.len());
        reads.retain(|value| seen.insert(*value));
        self.cost = self.cost.saturating_add(u64::try_from(reads.len()).unwrap_or(u64::MAX)).saturating_add(1);
        self.reads.insert(statement.id, reads);
    }
}

fn clause_id(clause: &Clause) -> Id {
    match &clause.kind {
        ClauseKind::In(clause) => clause.id,
        ClauseKind::Carry(carry) => carry.id,
    }
}

impl<'a> LoopBody<'a> {
    fn of(body: &'a Body, resolved: &Resolved, outer: &Outer) -> Self {
        let mut found = LoopBody {
            lines: Vec::with_capacity(body.statements.len()),
            definer: HashMap::new(),
            readers: HashMap::new(),
            maker: HashMap::new(),
            until: None,
        };
        for (index, statement) in body.statements.iter().enumerate() {
            let structure = is_structure(statement);
            let mut reads = Vec::new();
            if structure {
                reads.extend(outer.reads.get(&statement.id).into_iter().flatten().copied());
            } else {
                own_reads(statement, resolved, &mut reads);
            }
            let mut gives = Vec::new();
            gives_of(statement, resolved, &mut gives);
            let mut nexts = Vec::new();
            if let StatementKind::Binding { targets, .. } = &statement.kind {
                for target in targets.iter() {
                    if let Line::Next(id, _) = target
                        && let Meaning::Value(carry) = resolved.of(*id)
                    {
                        nexts.push(carry);
                    }
                }
            }
            let kind = match &statement.kind {
                StatementKind::Until(_) => Kind::Until,
                StatementKind::Gather(..) => Kind::Gather,
                _ if structure => Kind::Structure,
                // As pass 5 has it, a name alone is no node (5.1); a field read is one.
                StatementKind::Binding { value: Rhs::Operand(Operand::Path(path)), targets } if path.rest.is_empty() && targets.len() == 1 => {
                    match reads.first() {
                        Some(value) => Kind::Naming(*value),
                        None => Kind::Node,
                    }
                }
                _ => Kind::Node,
            };
            if kind == Kind::Until && found.until.is_none() {
                found.until = Some(index);
            }
            for value in &gives {
                found.definer.entry(*value).or_insert(index);
            }
            for carry in &nexts {
                found.maker.entry(*carry).or_insert(index);
            }
            let mut seen = HashSet::new();
            for value in &reads {
                if seen.insert(*value) {
                    found.readers.entry(*value).or_default().push(index);
                }
            }
            found.lines.push(BodyLine { statement, kind, reads, gives, nexts });
        }
        found
    }

    /// The values given to a `next` by a line `next x = v`: `v`, and what it names, through the names of the body. A node that
    /// binds `next x` itself gives no value that another line reads.
    fn given_to_next(&self) -> HashSet<Id> {
        let mut given = HashSet::new();
        for line in &self.lines {
            let Kind::Naming(source) = line.kind else { continue };
            if line.nexts.is_empty() {
                continue;
            }
            let mut value = source;
            for _ in 0..=self.lines.len() {
                if !given.insert(value) {
                    break;
                }
                let Some(BodyLine { kind: Kind::Naming(next), .. }) = self.definer.get(&value).and_then(|line| self.lines.get(*line)) else {
                    break;
                };
                value = *next;
            }
        }
        given
    }

    /// The value that a name stands for, through the names of the body.
    fn named(&self, mut value: Id) -> Id {
        for _ in 0..=self.lines.len() {
            let Some(BodyLine { kind: Kind::Naming(source), .. }) = self.definer.get(&value).and_then(|line| self.lines.get(*line)) else {
                break;
            };
            value = *source;
        }
        value
    }
}

/// What the walks of the loops of a function share, found once: what its structures read, the names of its values.
#[derive(Default)]
struct Shared {
    outer: Option<Outer>,
    names: Option<HashSet<Name>>,
    /// By carry name, the name of its new value: the names of the function do not change while its loops are walked, so
    /// the search runs once per carry name, not again for each loop that traps a carry of that name (#678).
    fresh: HashMap<Name, String>,
}

impl<'a> Flow<'_, '_, '_, 'a, '_> {
    /// `LC4107`, in every `loop` and `for` of the function. A `for parallel` takes no `until` (`LC4004`).
    pub(super) fn judge_trap(&mut self, function: &'a Function) {
        let mut shared = Shared::default();
        self.trap_in(function, &function.body, &mut shared);
    }

    fn trap_in(&mut self, function: &'a Function, body: &'a Body, shared: &mut Shared) {
        for statement in &body.statements {
            if self.work == 0 {
                return;
            }
            let StatementKind::Binding { value, .. } = &statement.kind else { continue };
            match value {
                Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
                    for arm in value.arms() {
                        self.trap_in(function, &arm.body, shared);
                    }
                }
                Rhs::For(structure) => {
                    if !structure.parallel {
                        self.trap_loop(function, &structure.clauses, &structure.body, shared);
                    }
                    self.trap_in(function, &structure.body, shared);
                }
                Rhs::Loop(structure) => {
                    self.trap_loop(function, &structure.clauses, &structure.body, shared);
                    self.trap_in(function, &structure.body, shared);
                }
                Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => {}
            }
        }
    }

    /// Takes `cost` from the work allowed: `false` when it is spent, and nothing more is said.
    fn spend(&mut self, cost: usize) -> bool {
        let cost = u64::try_from(cost).unwrap_or(u64::MAX).saturating_add(1);
        if self.work < cost {
            self.work = 0;
            self.pass.cut_short = true;
            return false;
        }
        self.work -= cost;
        true
    }

    fn trap_loop(&mut self, function: &'a Function, clauses: &'a [Clause], body: &'a Body, shared: &mut Shared) {
        if !body.statements.iter().any(|statement| matches!(statement.kind, StatementKind::Until(_))) {
            return;
        }
        if shared.outer.is_none() {
            let outer = Outer::of(function, self.resolved);
            if !self.spend(usize::try_from(outer.cost).unwrap_or(usize::MAX)) {
                return;
            }
            shared.outer = Some(outer);
        }
        let Some(outer) = shared.outer.as_ref() else { return };
        let lines = LoopBody::of(body, self.resolved, outer);
        let read: usize = lines.lines.iter().map(|line| line.reads.len()).sum();
        if !self.spend(body.statements.len().saturating_add(read)) {
            return;
        }
        let Some(until) = lines.until else { return };
        let given = lines.given_to_next();
        for clause in clauses {
            let ClauseKind::Carry(carry) = &clause.kind else { continue };
            let Some(maker) = lines.maker.get(&carry.id).copied() else { continue };
            // The nodes that make the value given to `next`: back from it, through the names; and whether it depends on the
            // carry at all.
            let mut making: HashSet<usize> = HashSet::new();
            let mut values: Vec<Id> = Vec::new();
            match lines.lines.get(maker).map(|line| line.kind) {
                Some(Kind::Naming(source)) => {
                    // `next c = c`: its two values are one.
                    if lines.named(source) == carry.id {
                        continue;
                    }
                    values.push(source);
                }
                _ => {
                    making.insert(maker);
                    values.extend(lines.lines.get(maker).map_or(&[][..], |line| &line.reads[..]));
                }
            }
            let mut depends = false;
            let mut seen: HashSet<Id> = HashSet::new();
            while let Some(value) = values.pop() {
                if !self.spend(0) {
                    return;
                }
                if !seen.insert(value) {
                    continue;
                }
                if value == carry.id {
                    depends = true;
                    continue;
                }
                let Some((index, line)) = lines.definer.get(&value).and_then(|index| lines.lines.get(*index).map(|line| (*index, line))) else {
                    continue;
                };
                match line.kind {
                    Kind::Naming(source) => values.push(source),
                    Kind::Node | Kind::Structure => {
                        if making.insert(index) {
                            values.extend(line.reads.iter().copied());
                        }
                    }
                    Kind::Gather | Kind::Until => {}
                }
            }
            // The previous value: a `next` that the carry does not make.
            if !depends {
                continue;
            }
            // Forward from the carry, around those nodes, and stopping at a value given to a `next`.
            let mut reached = false;
            let mut tainted: HashSet<Id> = HashSet::from([carry.id]);
            let mut values = vec![carry.id];
            let mut passed: HashSet<usize> = HashSet::new();
            while let Some(value) = values.pop() {
                for reader in lines.readers.get(&value).map_or(&[][..], Vec::as_slice) {
                    if !self.spend(0) {
                        return;
                    }
                    if making.contains(reader) || !passed.insert(*reader) {
                        continue;
                    }
                    let Some(line) = lines.lines.get(*reader) else { continue };
                    match line.kind {
                        Kind::Until => reached = true,
                        Kind::Gather => {}
                        Kind::Naming(_) | Kind::Node | Kind::Structure => {
                            for value in &line.gives {
                                if !given.contains(value) && tainted.insert(*value) {
                                    values.push(*value);
                                }
                            }
                        }
                    }
                }
            }
            if !reached {
                continue;
            }
            // The lines of the trap: back from the `until` through the values that the walk reached, so that a line that only
            // makes the `next` of another carry is not rewritten.
            let mut trap: HashSet<usize> = HashSet::from([until]);
            let mut pending = vec![until];
            while let Some(index) = pending.pop() {
                for value in lines.lines.get(index).map_or(&[][..], |line| &line.reads[..]) {
                    if !self.spend(0) {
                        return;
                    }
                    if *value != carry.id
                        && tainted.contains(value)
                        && let Some(definer) = lines.definer.get(value)
                        && passed.contains(definer)
                        && trap.insert(*definer)
                    {
                        pending.push(*definer);
                    }
                }
            }
            // The new value: the name a `next c = d` gives it already, or a name that no value of the function bears.
            let new_name = match lines.lines.get(maker).map(|line| (&line.statement.kind, line.kind)) {
                Some((StatementKind::Binding { value: Rhs::Operand(Operand::Path(path)), .. }, Kind::Naming(_))) => {
                    self.names().resolve(path.first).to_owned()
                }
                _ => match shared.fresh.get(&carry.name) {
                    Some(name) => name.clone(),
                    None => {
                        if shared.names.is_none() {
                            shared.names = Some(function_names(function));
                        }
                        let (name, tries) = fresh_name(self.names().resolve(carry.name), shared.names.as_ref(), self.names());
                        if !self.spend(tries) {
                            return;
                        }
                        shared.fresh.insert(carry.name, name.clone());
                        name
                    }
                },
            };
            let fix = self.fix_lines(&lines, maker, carry.id, carry.name, &new_name, &trap);
            let Some(line) = lines.lines.get(until) else { continue };
            self.say_trap(carry.name, &new_name, line.statement, fix.as_deref());
        }
    }

    /// The lines of the fix (spec 6.3), written from the program: the line that makes the next value binds it to `new_name`,
    /// or keeps the name it has; each line of the trap that reads the carry reads that name instead; and `next c = new_name`. `None` when they cannot be written soundly: a structure among them, whose text is only its head, a
    /// name that is also a unit, too many lines, or no more work allowed.
    fn fix_lines(&mut self, lines: &LoopBody<'a>, maker: usize, carry: Id, name: Name, new_name: &str, trap: &HashSet<usize>) -> Option<Vec<String>> {
        let names = self.names();
        let carry_text = names.resolve(name).to_owned();
        let made = lines.lines.get(maker)?;
        let mut fix = Vec::new();
        match made.kind {
            Kind::Naming(_) => {}
            Kind::Node => {
                let text = write_line(made.statement, names);
                let (label, line) = split_label(&text);
                let (head, rest) = line.split_once(" = ")?;
                let wanted = format!("next {carry_text}");
                if head.split(", ").filter(|target| *target == wanted).count() != 1 {
                    return None;
                }
                let targets: Vec<&str> = head.split(", ").map(|target| if target == wanted { new_name } else { target }).collect();
                fix.push(format!("{label}{} = {rest}", targets.join(", ")));
            }
            _ => return None,
        }
        let mut readers: Vec<usize> = lines
            .readers
            .get(&carry)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .copied()
            .filter(|reader| *reader != maker && trap.contains(reader))
            .collect();
        readers.sort_unstable();
        if readers.len() > MAX_FIX_LINES {
            return None;
        }
        for reader in readers {
            let line = lines.lines.get(reader)?;
            if matches!(line.kind, Kind::Structure) {
                return None;
            }
            let text = write_line(line.statement, names);
            if !self.spend(text.len()) {
                return None;
            }
            let (label, body) = split_label(&text);
            let (before, rest) = match body.split_once(" = ") {
                Some((head, rest)) => (format!("{head} = "), rest),
                None => match body.strip_prefix("until ") {
                    Some(rest) => ("until ".to_owned(), rest),
                    None => (String::new(), body),
                },
            };
            let (rewritten, count) = renamed(rest, &carry_text, new_name);
            // Each read of the carry, and nothing else: a unit of that name would be renamed too.
            if count != line.reads.iter().filter(|value| **value == carry).count() {
                return None;
            }
            fix.push(format!("{label}{before}{rewritten}"));
        }
        if made.kind == Kind::Node {
            fix.push(format!("next {carry_text} = {new_name}"));
        }
        Some(fix)
    }

    fn say_trap(&mut self, carry: Name, new_name: &str, until: &'a Statement, fix: Option<&[String]>) {
        let text = cut_text(self.names().resolve(carry)).into_owned();
        let message = format!(
            "this `until` reads the carry `{text}` as it was when the iteration started, not the value given to `next {text}`: the loop \
             stops one iteration later (6.3)"
        );
        let title = match fix {
            Some(lines) => {
                let lines: Vec<String> = lines.iter().map(|line| format!("`{}`", cut_text(line))).collect();
                format!("Name the value given to `next {text}` and read it in the `until`: {}", lines.join(", "))
            }
            None => format!("Name the value given to `next {text}`, `{}`, and read it in the `until`", cut_text(new_name)),
        };
        let mut diagnostic: Diagnostic = at(Code::Lc4107, message, &self.scope.file.shown, &self.scope.model.source_map, until.id);
        diagnostic.function = self.scope.function.map(|name| cut_text(name).into_owned());
        diagnostic.node = Some(node_of(until, self.pass.names));
        diagnostic.fixes = vec![Fix { title, edits: Vec::new() }];
        self.pass.push(self.scope.library, diagnostic);
    }
}

/// The label of a line as the text writes it (`#inc: `), and the rest.
fn split_label(text: &str) -> (&str, &str) {
    if text.starts_with('#')
        && let Some(at) = text.find(": ")
    {
        return text.split_at(at + 2);
    }
    ("", text)
}

/// Every name that a value of the function bears: its inputs and outputs, the targets of its lines, its carries and clauses,
/// the bindings of its patterns.
fn function_names(function: &Function) -> HashSet<Name> {
    let mut names: HashSet<Name> = HashSet::new();
    names.extend(function.signature.params.iter().map(|param| param.name));
    names.extend(function.signature.outputs.iter().map(|output| output.name));
    let mut pending: Vec<&Body> = vec![&function.body];
    while let Some(body) = pending.pop() {
        for statement in &body.statements {
            let StatementKind::Binding { targets, value } = &statement.kind else { continue };
            for target in targets.iter() {
                if let Line::Name(_, name) = target {
                    names.insert(*name);
                }
            }
            match value {
                Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
                    for arm in value.arms() {
                        names.extend(arm.pattern.bindings().iter().map(|binding| binding.name));
                        pending.push(&arm.body);
                    }
                }
                Rhs::For(structure) => {
                    names.extend(structure.clauses.iter().map(clause_name));
                    pending.push(&structure.body);
                }
                Rhs::Loop(structure) => {
                    names.extend(structure.clauses.iter().map(clause_name));
                    pending.push(&structure.body);
                }
                Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => {}
            }
        }
    }
    names
}

fn clause_name(clause: &Clause) -> Name {
    match &clause.kind {
        ClauseKind::In(clause) => clause.name,
        ClauseKind::Carry(carry) => carry.name,
    }
}

/// A name for the new value that no value of the function bears: `c1`, `c2`… after the carry, `_` before the number when
/// the carry ends with a digit (N-14); and the names it tried. Each try but the last is a name of `taken`, and a name of
/// `taken` is tried for at most two carry names (`c1_2` for `c1` and for `c1_`): searched once per carry name, the tries of a
/// function are linear in its names.
fn fresh_name(carry: &str, taken: Option<&HashSet<Name>>, names: &labcraft_types::Interner) -> (String, usize) {
    let separator = if carry.ends_with(|c: char| c.is_ascii_digit()) { "_" } else { "" };
    let mut number = 1_u64;
    let mut tries = 1_usize;
    loop {
        let candidate = format!("{carry}{separator}{number}");
        let used = names.find(&candidate).is_some_and(|name| taken.is_some_and(|taken| taken.contains(&name)));
        if !used || number == u64::MAX {
            return (candidate, tries);
        }
        number += 1;
        tries = tries.saturating_add(1);
    }
}

/// `text` with each read of the name `from` made a read of `to`, and how many: a whole name, not a field after a `.`, not the
/// name of an argument before its `:`, nothing between quotes.
fn renamed(text: &str, from: &str, to: &str) -> (String, usize) {
    let mut out = String::with_capacity(text.len());
    let mut count = 0;
    let mut quoted = false;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c == '"' {
            quoted = !quoted;
            out.push(c);
            continue;
        }
        if quoted || !(c.is_alphanumeric() || c == '_') {
            out.push(c);
            if quoted
                && c == '\\'
                && let Some((_, next)) = chars.next()
            {
                out.push(next);
            }
            continue;
        }
        let mut end = at + c.len_utf8();
        while let Some((next_at, next)) = chars.peek().copied() {
            if next.is_alphanumeric() || next == '_' {
                end = next_at + next.len_utf8();
                chars.next();
            } else {
                break;
            }
        }
        let word = text.get(at..end).unwrap_or_default();
        let after_dot = text.get(..at).is_some_and(|before| before.ends_with('.'));
        let before_colon = text.get(end..).is_some_and(|after| after.trim_start().starts_with(':'));
        if word == from && !after_dot && !before_colon {
            out.push_str(to);
            count += 1;
        } else {
            out.push_str(word);
        }
    }
    (out, count)
}
