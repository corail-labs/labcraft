//! The carry trap (spec 6.3, #14, `LC4107`): in the body of a loop, a carry holds the value it had when the iteration started,
//! not the one given to its `next`. The `until` of a `loop` or of a `for` that reads a carry by a path that shares no node with the
//! path from that carry to the value given to its `next` stops one iteration later than its author expects.
//!
//! No warning either when the path passes through a value given to a `next` of any carry of the loop (decision of the owner,
//! 2026-12-07): the `until` then reads a value of the next iteration, as `landed` reads `ny`, the `next y` of `projectile`.
//!
//! One walk of the dataflow of the body for each carry: back from its `next` to the nodes that make that value, then forward from
//! the carry, through every node but those, and through no value given to a `next`. A structure in the body is one node, whatever
//! its arms yield; a new name (`x = y`) is no node, and the value it names goes on.

use std::collections::{HashMap, HashSet};

use labcraft_format::write_line;
use labcraft_graph::{Arg, Body, Clause, ClauseKind, Function, Id, Operand, Rhs, Statement, StatementKind, Target as Line};
use labcraft_types::{Code, Diagnostic, Fix, Name, cut_text};

use super::{Flow, at, node_of};
use crate::resolved::{Meaning, Resolved};

/// What a line of a loop body is to the walk.
enum Kind {
    /// `x = y`: the value of `y`, under another name.
    Naming(Id),
    /// A node, or a structure: what it reads makes what it gives.
    Node,
    /// `collect` or `last`: what it reads leaves the loop.
    Gather,
    Until,
}

/// A line of the body, top level only: a structure in it counts once.
struct BodyLine<'a> {
    statement: &'a Statement,
    kind: Kind,
    /// The values it reads, at any depth for a structure.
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

/// The values that a line reads, through the bodies of a structure: a value it binds inside reads nothing outside.
fn statement_reads(statement: &Statement, resolved: &Resolved, out: &mut Vec<Id>) {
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
            for arm in &branching.arms {
                body_reads(&arm.body, resolved, out);
                for value in &arm.yields.values {
                    value_read(value, resolved, out);
                }
            }
        }
        StatementKind::Binding { value: Rhs::For(structure), .. } => {
            clauses_read(&structure.clauses, resolved, out);
            body_reads(&structure.body, resolved, out);
        }
        StatementKind::Binding { value: Rhs::Loop(structure), .. } => {
            clauses_read(&structure.clauses, resolved, out);
            body_reads(&structure.body, resolved, out);
        }
    }
}

fn body_reads(body: &Body, resolved: &Resolved, out: &mut Vec<Id>) {
    for statement in &body.statements {
        statement_reads(statement, resolved, out);
    }
}

impl<'a> LoopBody<'a> {
    fn of(body: &'a Body, resolved: &Resolved) -> Self {
        let mut found = LoopBody { lines: Vec::with_capacity(body.statements.len()), definer: HashMap::new(), readers: HashMap::new(), until: None };
        for (index, statement) in body.statements.iter().enumerate() {
            let mut reads = Vec::new();
            statement_reads(statement, resolved, &mut reads);
            let mut gives = Vec::new();
            let mut nexts = Vec::new();
            let targets: &[Line] = match &statement.kind {
                StatementKind::Binding { targets, .. } => targets,
                _ => &[],
            };
            for target in targets {
                match target {
                    Line::Name(id, _) => gives.push(match resolved.of(*id) {
                        Meaning::Value(output) => output,
                        _ => *id,
                    }),
                    Line::Next(id, _) => {
                        if let Meaning::Value(carry) = resolved.of(*id) {
                            nexts.push(carry);
                        }
                    }
                    Line::Skip(_) => {}
                }
            }
            let kind = match &statement.kind {
                StatementKind::Until(_) => Kind::Until,
                StatementKind::Gather(..) => Kind::Gather,
                // As pass 5 has it, a name alone is no node (5.1); a field read is one.
                StatementKind::Binding { value: Rhs::Operand(Operand::Path(path)), targets } if path.rest.is_empty() && targets.len() == 1 => {
                    match reads.first() {
                        Some(value) => Kind::Naming(*value),
                        None => Kind::Node,
                    }
                }
                _ => Kind::Node,
            };
            if matches!(kind, Kind::Until) && found.until.is_none() {
                found.until = Some(index);
            }
            for value in &gives {
                found.definer.entry(*value).or_insert(index);
            }
            for value in &reads {
                found.readers.entry(*value).or_default().push(index);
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

impl<'a> Flow<'_, '_, '_, 'a, '_> {
    /// `LC4107`, in every `loop` and `for` of the function. A `for parallel` takes no `until` (`LC4004`).
    pub(super) fn judge_trap(&mut self, function: &'a Function) {
        self.trap_in(&function.body);
    }

    fn trap_in(&mut self, body: &'a Body) {
        for statement in &body.statements {
            let StatementKind::Binding { value, .. } = &statement.kind else { continue };
            match value {
                Rhs::Match(branching) | Rhs::Handle(branching) => {
                    for arm in &branching.arms {
                        self.trap_in(&arm.body);
                    }
                }
                Rhs::For(structure) => {
                    if !structure.parallel {
                        self.trap_loop(&structure.clauses, &structure.body);
                    }
                    self.trap_in(&structure.body);
                }
                Rhs::Loop(structure) => {
                    self.trap_loop(&structure.clauses, &structure.body);
                    self.trap_in(&structure.body);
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

    fn trap_loop(&mut self, clauses: &'a [Clause], body: &'a Body) {
        if !body.statements.iter().any(|statement| matches!(statement.kind, StatementKind::Until(_))) {
            return;
        }
        if !self.spend(body.statements.len()) {
            return;
        }
        let lines = LoopBody::of(body, self.resolved);
        let Some(until) = lines.until else { return };
        let given = lines.given_to_next();
        for clause in clauses {
            let ClauseKind::Carry(carry) = &clause.kind else { continue };
            let Some(maker) = lines.lines.iter().position(|line| line.nexts.contains(&carry.id)) else { continue };
            // The nodes that make the value given to `next`: back from it, through the names.
            let mut making: HashSet<usize> = HashSet::new();
            let mut values: Vec<Id> = Vec::new();
            match lines.lines.get(maker).map(|line| &line.kind) {
                Some(Kind::Naming(source)) => {
                    // `next c = c`: its two values are one.
                    if lines.named(*source) == carry.id {
                        continue;
                    }
                    values.push(*source);
                }
                _ => {
                    making.insert(maker);
                    values.extend(lines.lines.get(maker).map_or(&[][..], |line| &line.reads[..]));
                }
            }
            let mut seen: HashSet<Id> = HashSet::new();
            while let Some(value) = values.pop() {
                if !self.spend(0) {
                    return;
                }
                if !seen.insert(value) {
                    continue;
                }
                let Some(line) = lines.definer.get(&value).and_then(|index| lines.lines.get(*index).map(|line| (*index, line))) else { continue };
                match line.1.kind {
                    Kind::Naming(source) => values.push(source),
                    Kind::Node => {
                        if making.insert(line.0) {
                            values.extend(line.1.reads.iter().copied());
                        }
                    }
                    Kind::Gather | Kind::Until => {}
                }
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
                        Kind::Naming(_) | Kind::Node => {
                            for value in &line.gives {
                                if !given.contains(value) && tainted.insert(*value) {
                                    values.push(*value);
                                }
                            }
                        }
                    }
                }
            }
            if reached && let Some(line) = lines.lines.get(until) {
                let fix = self.fix_lines(&lines, maker, until, carry.id, carry.name, &passed);
                self.say_trap(carry.name, line.statement, &fix);
            }
        }
    }

    /// The lines of the fix (spec 6.3), written from the program: the line that makes the next value binds it to a new name,
    /// `c1` for `c`, or keeps the name it has; each line on the way to the `until` that reads the carry reads that name instead;
    /// and `next c = c1`.
    fn fix_lines(&self, lines: &LoopBody<'a>, maker: usize, until: usize, carry: Id, name: Name, passed: &HashSet<usize>) -> Vec<String> {
        let names = self.names();
        let carry_text = names.resolve(name).to_owned();
        // The lines that the `until` waits for.
        let mut toward: HashSet<usize> = HashSet::from([until]);
        let mut pending = vec![until];
        while let Some(index) = pending.pop() {
            for value in lines.lines.get(index).map_or(&[][..], |line| &line.reads[..]) {
                if let Some(definer) = lines.definer.get(value)
                    && toward.insert(*definer)
                {
                    pending.push(*definer);
                }
            }
        }
        let Some(made) = lines.lines.get(maker) else { return Vec::new() };
        let mut fix = Vec::new();
        let new_name = match &made.statement.kind {
            StatementKind::Binding { value: Rhs::Operand(Operand::Path(path)), .. } if matches!(made.kind, Kind::Naming(_)) => {
                names.resolve(path.first).to_owned()
            }
            _ => {
                let new_name = format!("{carry_text}1");
                let text = write_line(made.statement, names);
                let (head, rest) = text.split_once(" = ").unwrap_or((text.as_str(), ""));
                let wanted = format!("next {carry_text}");
                let targets: Vec<&str> = head.split(", ").map(|target| if target == wanted { new_name.as_str() } else { target }).collect();
                fix.push(format!("{} = {rest}", targets.join(", ")));
                new_name
            }
        };
        let mut readers: Vec<usize> = lines
            .readers
            .get(&carry)
            .map_or(&[][..], Vec::as_slice)
            .iter()
            .copied()
            .filter(|reader| *reader != maker && toward.contains(reader) && (passed.contains(reader) || *reader == until))
            .collect();
        readers.sort_unstable();
        readers.dedup();
        for reader in readers {
            let Some(line) = lines.lines.get(reader) else { continue };
            let text = write_line(line.statement, names);
            let rewritten = match text.split_once(" = ") {
                Some((head, rest)) => format!("{head} = {}", renamed(rest, &carry_text, &new_name)),
                None => match text.strip_prefix("until ") {
                    Some(rest) => format!("until {}", renamed(rest, &carry_text, &new_name)),
                    None => renamed(&text, &carry_text, &new_name),
                },
            };
            fix.push(rewritten);
        }
        if !matches!(made.kind, Kind::Naming(_)) {
            fix.push(format!("next {carry_text} = {new_name}"));
        }
        fix
    }

    fn say_trap(&mut self, carry: Name, until: &'a Statement, fix: &[String]) {
        let text = cut_text(self.names().resolve(carry)).into_owned();
        let message = format!(
            "this `until` reads the carry `{text}` as it was when the iteration started, not the value given to `next {text}`: the loop \
             stops one iteration later (6.3)"
        );
        let lines: Vec<String> = fix.iter().map(|line| format!("`{}`", cut_text(line))).collect();
        let title = format!("Name the value given to `next {text}` and read it in the `until`: {}", lines.join(", "));
        let mut diagnostic: Diagnostic = at(Code::Lc4107, message, &self.scope.file.shown, &self.scope.model.source_map, until.id);
        diagnostic.function = self.scope.function.map(|name| cut_text(name).into_owned());
        diagnostic.node = Some(node_of(until, self.pass.names));
        diagnostic.fixes = vec![Fix { title, edits: Vec::new() }];
        self.pass.push(self.scope.library, diagnostic);
    }
}

/// `text` with each read of the name `from` made a read of `to`: a whole name, not a field after a `.`, not the name of an
/// argument before its `:`, nothing between quotes.
fn renamed(text: &str, from: &str, to: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut quoted = false;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if c == '"' {
            quoted = !quoted;
            out.push(c);
            continue;
        }
        if quoted || !(c.is_alphanumeric() || c == '_') {
            if quoted && c == '\\' {
                out.push(c);
                if let Some((_, next)) = chars.next() {
                    out.push(next);
                }
                continue;
            }
            out.push(c);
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
        if word == from && !after_dot && !before_colon { out.push_str(to) } else { out.push_str(word) }
    }
    out
}
