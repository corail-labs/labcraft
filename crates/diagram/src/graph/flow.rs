//! The frames of the bodies and the wires between terminals: a value from outside a structure crosses each edge on its
//! way, one wire per frame, its readers inside sharing the part outside (spec 11, notation 5).

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap, HashSet};

use labcraft_check::{Meaning, NoNotch, PlacedNotch, carry_is_no_notch};
use labcraft_format::{write_operand, write_pattern};
use labcraft_graph::{
    Body, Carry, Clause, ClauseKind, Constant, Gather, Id, LayoutKind, NamedType, Operand, OrderRef, Path, Pattern, Rhs, Signature, Statement,
    StatementKind, Target, TypeExpr,
};
use labcraft_types::{Name, TyId, cut_text};

use crate::constant::{Constant as Written, Form};

use super::Within;
use super::{
    Base, BodyOf, Builder, CONSTANT_BYTES, Counts, Edge, End, Family, FrameTerminal, Graph, Kind, Node, Slot, Structure, StructureKind, Terminal,
    TooLarge, Walked, Way, Wire, path_text,
};

/// What the walk of a function learns, which the wires need.
#[derive(Default)]
pub(super) struct Flow {
    pub statement_node: HashMap<Id, usize>,
    pub label_node: HashMap<Id, usize>,
    /// The nodes that each name of the `layout` section designates (spec 11).
    pub designations: HashMap<(bool, Name), Vec<usize>>,
    /// Where each value is defined: its body, where its wires start there, its name and its type.
    defs: HashMap<Id, (usize, End, String, TyId)>,
    /// The value that each name of the function names for an open wire (spec 11), its first one in the body that binds it;
    /// none for a name that several bodies bind, whose wire has no frame (`LC5006`).
    named: HashMap<Name, Option<(usize, Id)>>,
    /// What each name of the function, or each label (`true`), can name in a `wire` entry (spec 11), one for each body that binds it.
    pub ids: HashMap<(bool, Name), Vec<Id>>,
    /// The value that each second name (`m = s`) names, through a chain of them; none for a name whose line reads a field.
    roots: HashMap<Id, Id>,
    /// The names with something on the way from where their wire starts, by what defines them: second names (`m = s.low`, then `n = m`), and
    /// the outputs of the function that a node gives converted (`n = core.abs(x)`, spec 3.3).
    second_names: HashMap<Id, SecondName>,
    /// The line of each second name (`m = s`), by what defines the name: the name itself, which names the notch by which it enters a structure
    /// (spec 11), and what the line reads, as [`Start::value`].
    read_by_line: HashMap<Id, (Name, (usize, End))>,
    /// The output of the function that a name binds, by the id of that output.
    outputs: HashMap<Id, usize>,
    /// The outputs of the function that a line binds by giving a wire a second name (`n = x`), by their ids.
    pub outputs_by_second_name: Vec<Id>,
    /// These outputs, and the further names that lines give them (`j = n`): what the readers of [`Wire::by_output`] read.
    by_output: HashSet<Id>,
    /// The `next` box of each carry: its body and its index on the right.
    nexts: HashMap<Id, (usize, usize)>,
    /// The carries that the body of their loop reads, itself or in a structure in it.
    carries_read: HashSet<Id>,
    /// The notch of an outer value on the left of a body: by body and value.
    notches: HashMap<(usize, Id), usize>,
    /// The input of a structure through which an outer value enters it: by node and value.
    crossings: HashMap<(usize, Id), usize>,
    /// The structures whose inputs on the header are already in `crossings`, by the values they read.
    indexed: HashSet<usize>,
    /// The values that an entry of `layout` gives a notch of their own (spec 11), by the node of the structure: the selector that reads one
    /// does not serve as its notch.
    placed: HashSet<(usize, Id)>,
    /// For each input of a structure that an outer value takes, its notch in each body that reads it: the number of
    /// the body among the bodies of the structure, and the index of the notch.
    pub arm_notches: HashMap<(usize, usize), Vec<(usize, usize)>>,
}

/// A name whose value is not the one where its wire starts (`m = s.low`).
#[derive(Clone)]
struct SecondName {
    /// The family of the value where the wire starts (`s`).
    family: Family,
    /// What stands between that value and the one it names.
    way: Way,
}

/// How far a value goes on its way into a body.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Last {
    /// Into the body, where something reads it or the edge of a loop shows it.
    Body,
    /// To the edge of the structure that holds the body, no further.
    Edge,
}

/// Where the wire of what a line reads starts, in the body of the line.
struct Start {
    from: End,
    /// What defines the name read.
    def: Id,
    /// The family of the value that stands there.
    family: Family,
    /// What stands between that value and the one that the name read names (`m`).
    way: Way,
    /// Where the value read is defined, in a body around the line or in that of the line: that body, and its terminal there.
    value: (usize, End),
}

impl Flow {
    /// Where the value `id` is defined, under the name that binds it.
    fn define(&mut self, id: Id, name: Name, def: (usize, End, String, TyId)) {
        let body = def.0;
        self.named
            .entry(name)
            .and_modify(|found| {
                if found.is_some_and(|(other, _)| other != body) {
                    *found = None;
                }
            })
            .or_insert(Some((body, id)));
        self.ids.entry((false, name)).or_default().push(id);
        self.defs.insert(id, def);
    }

    /// The value that `id` names, through its second names.
    pub fn root(&self, id: Id) -> Id {
        self.roots.get(&id).copied().unwrap_or(id)
    }

    /// The values that `name` names as the start of a `wire` entry.
    pub fn values_named(&self, name: (bool, Name)) -> HashSet<Id> {
        self.ids.get(&name).into_iter().flatten().map(|&id| self.root(id)).collect()
    }

    /// Where the open wire of `name` starts: the body that binds it, alone, and the terminal of its value there.
    pub fn open_start(&self, name: Name) -> Option<(usize, End)> {
        let (_, id) = (*self.named.get(&name)?)?;
        self.defs.get(&id).map(|&(body, end, _, _)| (body, end))
    }

    /// The input by which `value` enters a structure from outside: its node, and that input.
    pub(super) fn crossing(&self, structure: Id, value: Id) -> Option<(usize, usize)> {
        let node = *self.statement_node.get(&structure)?;
        self.crossings.get(&(node, value)).map(|&input| (node, input))
    }

    /// The end that gives the value `def`.
    pub(super) fn defined_at(&self, def: Id) -> Option<End> {
        self.defs.get(&def).map(|&(_, end, _, _)| end)
    }
}

impl<'a> Builder<'a> {
    fn frame_terminal(&self, name: String, ty: TyId, edge: Edge) -> FrameTerminal {
        FrameTerminal::new(self.terminal(name, ty, None, false), edge)
    }

    /// Whether both bounds of a range are wires: the end then enters a place below the start (notation 5.1).
    fn both_wired(&self, start: &Operand, end: &Operand) -> bool {
        !super::is_constant(start, self.resolved()) && !super::is_constant(end, self.resolved())
    }

    /// The frame of the function: its inputs on the left, its outputs on the right, in signature order (notation 2).
    pub(super) fn function_frame(&self, caption: String, signature: &Signature) -> BodyOf {
        let declared = self.checked.libraries.get(self.file.library as usize).and_then(|library| {
            let name = match &self.file.file.decl {
                labcraft_graph::Decl::Function(function) => function.name,
                labcraft_graph::Decl::Extern(external) => external.name,
                labcraft_graph::Decl::Type(declared) => declared.name,
            };
            library.functions.get(&name)
        });
        let left = signature
            .params
            .iter()
            .enumerate()
            .map(|(index, param)| {
                let ty = declared.and_then(|declared| declared.params.get(index)).map(|param| param.ty);
                let edge = if param.element { Edge::Element } else { Edge::Input };
                let mut terminal = self.frame_terminal(self.text(param.name), ty.unwrap_or(TyId::ERROR), edge);
                terminal.terminal.constant = param.default.as_ref().map(|default| {
                    Box::new(match default {
                        Constant::Operand(operand) => self.constant(operand),
                        // A variant with data shows alone too (notation 3.3).
                        Constant::Call(call) => {
                            let callee = match self.resolved().of(call.callee.id) {
                                Meaning::Variant { .. } => call.callee.segments().last().map(|name| self.text(name)).unwrap_or_default(),
                                _ => path_text(&call.callee, self.names),
                            };
                            let known = self.resolved().of(call.callee.id) != Meaning::None;
                            Written { text: format!("{callee}(\u{2026})"), form: if known { Form::List } else { Form::Unknown } }
                        }
                        Constant::Struct(lit) => {
                            let known = self.resolved().of(lit.id) != Meaning::None;
                            let text = format!("{} {{\u{2026}}}", path_text(&lit.path, self.names));
                            Written { text, form: if known { Form::Folded } else { Form::Unknown } }
                        }
                    })
                });
                let literal = param
                    .default
                    .as_ref()
                    .and_then(|default| super::whole(labcraft_format::write_constant(default, self.names, super::LITERAL_BYTES)));
                terminal.terminal.set_literal(literal);
                if param.variadic {
                    terminal.terminal.set_variadic();
                }
                self.unknown_type(&mut terminal.terminal, &param.ty, ty);
                terminal
            })
            .collect();
        let right = signature
            .outputs
            .iter()
            .enumerate()
            .map(|(index, output)| {
                let ty = declared.and_then(|declared| declared.outputs.get(index)).map(|output| output.ty);
                let mut terminal = self.frame_terminal(self.text(output.name), ty.unwrap_or(TyId::ERROR), Edge::Output);
                self.unknown_type(&mut terminal.terminal, &output.ty, ty);
                terminal
            })
            .collect();
        BodyOf {
            caption,
            pattern: String::new(),
            traced: String::new(),
            channel: false,
            unknown: false,
            arm: None,
            nodes: Vec::new(),
            owner: None,
            key: String::new(),
            left,
            right,
            slots: Vec::new(),
            pair: (None, None),
            wires: Vec::new(),
        }
    }

    /// Notes what a terminal of the frame of the function has in its type `ty` that `check` does not know, as the text writes it: the unit
    /// alone when that is all, else the whole type. `checked`: that type for `check`, none when it holds no such function.
    fn unknown_type(&self, terminal: &mut Terminal, ty: &TypeExpr, checked: Option<TyId>) {
        let mut element = ty;
        while let TypeExpr::Array(array) = element {
            element = &array.element;
        }
        let unknown = match element {
            TypeExpr::Named(NamedType { unit: Some(unit), .. }) if self.is_unknown_unit(unit) => self.unit_in_brackets(unit),
            _ if checked.is_some_and(|ty| self.types().has_error(ty)) => {
                cut_text(&labcraft_format::write_type(ty, self.names, CONSTANT_BYTES)).into_owned()
            }
            _ => return,
        };
        terminal.seldom_mut().unknown_type = Some(unknown);
    }

    /// The notifier that the source of an arm of an `events` names (spec 6.5): a value; an element is not one.
    fn notifier_of<'p>(&self, pattern: &'p Pattern) -> Option<&'p Path> {
        match pattern {
            Pattern::Source { source, .. } if matches!(self.resolved().of(source.id), Meaning::Value(_)) => Some(source),
            _ => None,
        }
    }

    /// A structure as a node: its header, its inputs (the first value of each register, what an `in` walks, the
    /// selector), and one output per name that its line binds, none when it gives nothing. The outer values read inside
    /// are added as inputs when the wires are made.
    pub(super) fn structure(&self, value: &Rhs, targets: &[Target]) -> (Kind<'a>, Vec<Terminal>, Vec<Terminal>) {
        let text = |operand: &Operand| cut_text(&write_operand(operand, self.names, CONSTANT_BYTES)).into_owned();
        let input = |name: String, operand: &Operand| self.input(name, operand, None);
        // A hole where a carry starts is of the type of the carry, when the text gives it.
        let start = |carry: &Carry| {
            let declared = matches!(carry.value, Operand::Hole(_)).then(|| self.resolved().ty(carry.id));
            let mut input = self.input(self.text(carry.name), &carry.value, declared);
            if carry.ty.is_some() {
                input.seldom_mut().typed = true;
            }
            if carry.value.gives_no_type() {
                input.seldom_mut().untyped_start = true;
            } else if carry.ty.is_some() {
                input.seldom_mut().literal_type = labcraft_check::literal_type(&carry.value, self.names, &labcraft_types::Limits::default());
            }
            // Where a value hides the initial one is known once the wires are made (`carries_hidden`).
            let why = match &carry.value {
                Operand::Hole(_) => Some(NoNotch::Hole),
                Operand::Path(path) if matches!(self.resolved().of(path.id), Meaning::Value(_)) => None,
                // A named constant has no type of its own (spec 5.1).
                _ => carry.ty.is_some().then_some(NoNotch::Typed),
            };
            if let Some(why) = why {
                input.seldom_mut().no_notch = Some(carry_is_no_notch(&self.text(carry.name), why));
            }
            input
        };
        let mut inputs = Vec::new();
        let mut range_ends = Vec::new();
        let mut sources = 0;
        let (kind, header, badge, parallel) = match value {
            Rhs::Loop(structure) => {
                inputs.extend(structure.clauses.iter().filter_map(|clause| match &clause.kind {
                    ClauseKind::Carry(carry) => Some(start(carry)),
                    ClauseKind::In(_) => None,
                }));
                (StructureKind::Loop, "loop".to_owned(), structure.continue_on_error.then_some("continue_on_error"), false)
            }
            Rhs::For(structure) => {
                let mut walked = Vec::new();
                for clause in &structure.clauses {
                    match &clause.kind {
                        ClauseKind::Carry(carry) => inputs.push(start(carry)),
                        ClauseKind::In(clause) => {
                            let mut terminal = input(self.text(clause.name), &clause.source);
                            let source = match &clause.end {
                                Some(end) => {
                                    let ends = self.reads(end);
                                    if let (true, Some(&(read, _))) = (self.both_wired(&clause.source, end), ends.first()) {
                                        range_ends.push((inputs.len(), read));
                                    }
                                    terminal.reads.extend(ends);
                                    terminal.set_in_parts(super::values_of(&terminal.reads));
                                    format!("{}..{}", text(&clause.source), text(end))
                                }
                                None => text(&clause.source),
                            };
                            walked.push(format!("{} in {source}", self.text(clause.name)));
                            terminal.seldom_mut().walks = Some(source);
                            inputs.push(terminal);
                        }
                    }
                }
                let keyword = if structure.parallel { "for parallel" } else { "for" };
                (StructureKind::For, format!("{keyword} {}", walked.join(", ")), None, structure.parallel)
            }
            Rhs::Match(branching) | Rhs::Handle(branching) => {
                let (kind, keyword) =
                    if matches!(value, Rhs::Handle(_)) { (StructureKind::Handle, "handle") } else { (StructureKind::Match, "match") };
                let selector = text(&branching.selector);
                inputs.push(input(selector.clone(), &branching.selector));
                (kind, format!("{keyword} {selector}"), None, false)
            }
            // Each notifier by its name, in the order of the arms, then the duration of its `timeout` below them (notation
            // 5.3); an element enters by no wire.
            Rhs::Events(events) => {
                for source in events.arms.iter().filter_map(|arm| self.notifier_of(&arm.pattern)) {
                    let path = Operand::Path(source.clone());
                    inputs.push(input(text(&path), &path));
                }
                sources = inputs.len();
                inputs.extend(events.arms.iter().find_map(|arm| match &arm.pattern {
                    Pattern::Timeout { duration, .. } => Some(input("timeout".to_owned(), duration)),
                    _ => None,
                }));
                (StructureKind::Events, "events".to_owned(), None, false)
            }
            Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => (StructureKind::Loop, String::new(), None, false),
        };
        let outputs = shown_targets(value, targets)
            .iter()
            .enumerate()
            .map(|(index, target)| self.output_of(targets, index, &self.target_text(target)))
            .collect();
        let own_inputs = inputs.len();
        let structure = Structure {
            kind,
            header: cut_text(&header).into_owned(),
            badge,
            parallel,
            inputs_at: Vec::new(),
            within: Within::default(),
            unread: Vec::new(),
            pair: None,
            range_ends,
            own_inputs,
            sources,
        };
        (Kind::Structure(structure), inputs, outputs)
    }

    /// The frame of a body of a structure, before its notches: the registers and the `in` of a loop on the left, its
    /// `next` boxes, its `collect` and its `until` on the right; the values that the patterns of an arm bind on the left,
    /// what it yields on the right.
    pub(super) fn structure_frame(&self, statement: &Statement, arm: Option<usize>, body: &Body, key: String) -> BodyOf {
        let StatementKind::Binding { targets, value } = &statement.kind else { return self.function_frame(String::new(), &Signature::default()) };
        let mut frame = BodyOf {
            caption: String::new(),
            pattern: String::new(),
            traced: String::new(),
            channel: false,
            unknown: false,
            arm,
            nodes: Vec::new(),
            owner: None,
            key,
            left: Vec::new(),
            right: Vec::new(),
            slots: Vec::new(),
            pair: (None, None),
            wires: Vec::new(),
        };
        match value {
            Rhs::Loop(_) | Rhs::For(_) => {
                let clauses = match value {
                    Rhs::Loop(structure) => &structure.clauses,
                    Rhs::For(structure) => &structure.clauses,
                    _ => return frame,
                };
                let mut carries = 0;
                for clause in clauses {
                    match &clause.kind {
                        ClauseKind::Carry(carry) => {
                            let ty = self.resolved().ty(carry.id);
                            frame.left.push(self.frame_terminal(self.text(carry.name), ty, Edge::Register));
                            frame.right.push(self.frame_terminal(format!("next {}", self.text(carry.name)), ty, Edge::Register));
                            carries += 1;
                        }
                        ClauseKind::In(clause) => {
                            let edge = if clause.end.is_some() { Edge::Range } else { Edge::In };
                            let mut terminal = self.frame_terminal(self.text(clause.name), self.resolved().ty(clause.id), edge);
                            if let Some(end) = &clause.end {
                                // Each bound in its place, as the text writes it; `·` for one that a wire gives.
                                let bound = |operand: &Operand| {
                                    if super::is_constant(operand, self.resolved()) { self.constant_text(operand) } else { "\u{B7}".to_owned() }
                                };
                                terminal.start = Some(format!("{}..{}", bound(&clause.source), bound(end)));
                                terminal.unknown_bound = self.is_unknown(&clause.source) || self.is_unknown(end);
                                terminal.wired =
                                    [&clause.source, end].into_iter().filter(|bound| !super::is_constant(bound, self.resolved())).count();
                            }
                            frame.left.push(terminal)
                        }
                    }
                }
                let mut collects = 0;
                for line in &body.statements {
                    match &line.kind {
                        StatementKind::Gather(gather, operand) => {
                            let (edge, missing) = match gather {
                                Gather::Collect => (Edge::Collect, "[ ]"),
                                Gather::Last => (Edge::Last, "]"),
                            };
                            let name = targets.get(carries + collects).map_or_else(|| missing.to_owned(), |target| self.target_text(target));
                            let mut terminal = self.filled_by(name, operand, edge);
                            terminal.line = self.file.source_map.span(line.id).map_or(0, |span| span.start.line);
                            frame.right.push(terminal);
                            collects += 1;
                        }
                        StatementKind::Until(_) => {}
                        StatementKind::Binding { .. } | StatementKind::Call(_) => {}
                    }
                }
                if let Some(operand) = body.statements.iter().find_map(|line| match &line.kind {
                    StatementKind::Until(operand) => Some(operand),
                    _ => None,
                }) {
                    let mut until = self.filled_by("until".to_owned(), operand, Edge::Until);
                    // It takes a `bool`, also where a hole says no type.
                    until.terminal.family = Family { base: Base::Bool, dimensions: 0 };
                    frame.right.push(until);
                }
            }
            Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
                let Some(arm_of) = arm.and_then(|number| value.arms().get(number)) else { return frame };
                let titles: Vec<String> = arm_of
                    .patterns()
                    .map(|pattern| match pattern {
                        Pattern::Wildcard { binding, .. } => crate::other_tab(binding.as_ref().map(|binding| self.text(binding.name)).as_deref()),
                        // The variant alone, as for a constant (notation 3.1): `RunStep`, `Value(v)`.
                        Pattern::Variant { path, bindings, .. } => {
                            let variant = path.segments().last().map(|name| self.text(name)).unwrap_or_default();
                            if bindings.is_empty() {
                                variant
                            } else {
                                let names: Vec<String> = bindings.iter().map(|binding| self.text(binding.name)).collect();
                                format!("{variant}({})", names.join(", "))
                            }
                        }
                        _ => write_pattern(pattern, self.names, CONSTANT_BYTES),
                    })
                    .collect();
                frame.caption = cut_text(&titles.join(", ")).into_owned();
                frame.channel = arm_of.patterns().any(|pattern| self.notifier_of(pattern).is_some());
                frame.unknown = arm_of.patterns().any(|pattern| match pattern {
                    Pattern::Variant { path, .. } | Pattern::Source { source: path, .. } => self.resolved().of(path.id) == Meaning::None,
                    _ => false,
                });
                let written: Vec<String> = arm_of
                    .patterns()
                    .map(|pattern| match pattern {
                        Pattern::Wildcard { binding: None, .. } => "other".to_owned(),
                        Pattern::Wildcard { binding: Some(binding), .. } => format!("other ({})", self.text(binding.name)),
                        _ => write_pattern(pattern, self.names, CONSTANT_BYTES),
                    })
                    .collect();
                frame.pattern = cut_text(&written.join(", ")).into_owned();
                // As the runtime writes it, whole: two arms never read the same (`runtime::trace`).
                let traced: Vec<String> = arm_of.patterns().map(|pattern| write_pattern(pattern, self.names, usize::MAX)).collect();
                frame.traced = traced.join(", ");
                for pattern in arm_of.patterns() {
                    let variant = match pattern {
                        Pattern::Variant { path, .. } => path.segments().last().map(|name| self.names.resolve(name).to_owned()),
                        _ => None,
                    };
                    for (place, binding) in pattern.bindings().iter().enumerate() {
                        let mut terminal = self.frame_terminal(self.text(binding.name), self.resolved().ty(binding.id), Edge::Bound);
                        terminal.bound = Some((variant.clone(), place));
                        frame.left.push(terminal);
                    }
                }
                for (index, target) in shown_targets(value, targets).iter().enumerate() {
                    let mut terminal = self.output_of(targets, index, &self.target_text(target));
                    terminal.ignored = false;
                    if let Some(operand) = arm_of.yields.values.get(index) {
                        terminal.set_in_parts(self.values_in(operand));
                        if super::is_constant(operand, self.resolved()) {
                            terminal.constant = Some(Box::new(self.constant(operand)));
                            terminal.set_literal(self.literal(operand));
                        }
                    }
                    frame.right.push(FrameTerminal::new(terminal, Edge::Yield));
                }
            }
            Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => {}
        }
        frame
    }

    /// A terminal on the right of a loop, the `until` or what a `collect` or a `last` takes: a constant there is in its box
    /// beside its name, a hole in the pill `?` (notation 2.5).
    fn filled_by(&self, name: String, operand: &Operand, edge: Edge) -> FrameTerminal {
        let mut terminal = self.frame_terminal(name, self.resolved().ty(operand.id()), edge);
        terminal.terminal.set_in_parts(self.values_in(operand));
        if super::is_constant(operand, self.resolved()) {
            terminal.terminal.constant = Some(Box::new(self.constant(operand)));
            terminal.terminal.set_literal(self.literal(operand));
        }
        terminal
    }

    /// The wires of every body: first where each value is defined, then, in the order of the lines, what each line reads.
    pub(super) fn wires(
        &self,
        graph: &mut Graph<'a>,
        walked: &[Walked<'a>],
        flow: &mut Flow,
        counts: &mut Counts,
        max_terminals: u64,
    ) -> Result<(), TooLarge> {
        let function = match &self.file.file.decl {
            labcraft_graph::Decl::Function(function) => function,
            _ => return Ok(()),
        };
        for (index, param) in function.signature.params.iter().enumerate() {
            let ty = graph.bodies.first().and_then(|body| body.left.get(index)).map_or(TyId::ERROR, |terminal| terminal.terminal.ty);
            let def = (0, End::Left(index), self.text(param.name), ty);
            // An element parameter names an element of the panel, and is no value (spec 10.1).
            if param.element {
                flow.defs.insert(param.id, def);
            } else {
                flow.define(param.id, param.name, def);
            }
        }
        for (index, output) in function.signature.outputs.iter().enumerate() {
            flow.outputs.insert(output.id, index);
        }
        let placed = self.notch_entries(flow);
        flow.placed = placed.iter().map(|&(node, notch, _)| (node, notch.value)).collect();
        // Where each value is defined.
        for (body_index, (owner, arm, body, _)) in walked.iter().enumerate() {
            if let Some(StatementKind::Binding { value, .. }) = owner.map(|owner| &owner.kind) {
                let clauses = match value {
                    Rhs::Loop(structure) => Some(&structure.clauses),
                    Rhs::For(structure) => Some(&structure.clauses),
                    _ => None,
                };
                let mut carries = 0;
                for (index, clause) in clauses.into_iter().flatten().enumerate() {
                    match &clause.kind {
                        ClauseKind::Carry(carry) => {
                            let ty = self.resolved().ty(carry.id);
                            flow.define(carry.id, carry.name, (body_index, End::Left(index), self.text(carry.name), ty));
                            flow.nexts.insert(carry.id, (body_index, carries));
                            carries += 1;
                        }
                        ClauseKind::In(clause) => {
                            flow.define(
                                clause.id,
                                clause.name,
                                (body_index, End::Left(index), self.text(clause.name), self.resolved().ty(clause.id)),
                            );
                        }
                    }
                }
                if let (Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_), Some(number)) = (value, arm)
                    && let Some(arm) = value.arms().get(*number)
                {
                    let mut index = 0;
                    for pattern in arm.patterns() {
                        for binding in pattern.bindings() {
                            flow.define(
                                binding.id,
                                binding.name,
                                (body_index, End::Left(index), self.text(binding.name), self.resolved().ty(binding.id)),
                            );
                            index += 1;
                        }
                    }
                }
            }
            for statement in &body.statements {
                let Some(&node) = flow.statement_node.get(&statement.id) else { continue };
                let StatementKind::Binding { targets, .. } = &statement.kind else { continue };
                for (index, target) in targets.iter().enumerate() {
                    let (Target::Name(id, name) | Target::Next(id, name)) = target else { continue };
                    let entry = (body_index, End::Node { node, terminal: index }, self.text(*name), self.resolved().ty(*id));
                    if let (Target::Name(..), Meaning::Value(output)) = (target, self.resolved().of(*id))
                        && flow.outputs.contains_key(&output)
                    {
                        flow.defs.insert(output, entry.clone());
                        flow.roots.insert(*id, output);
                        // The wire of each reader starts at the node, before the conversion into the output, and shows that conversion (notation 4.2).
                        if let Some(way) = self.way(&Way::default(), "", *id) {
                            let family = super::family(self.types(), &self.checked.libraries, entry.3, &self.holds);
                            flow.second_names.insert(output, SecondName { family, way: *way });
                        }
                    }
                    match target {
                        Target::Name(..) => flow.define(*id, *name, entry),
                        _ => {
                            flow.defs.insert(*id, entry);
                        }
                    }
                }
            }
        }
        // What each line reads, in the order of the lines: a new name for a wire is defined where it is met.
        for (body_index, (owner, arm, body, order)) in walked.iter().enumerate() {
            let mut collects =
                graph.bodies.get(body_index).map_or(0, |frame| frame.right.iter().take_while(|terminal| terminal.edge == Edge::Register).count());
            let until = graph.bodies.get(body_index).and_then(|frame| frame.right.iter().position(|terminal| terminal.edge == Edge::Until));
            let collect_of: HashMap<Id, usize> = body
                .statements
                .iter()
                .filter(|line| matches!(line.kind, StatementKind::Gather(_, _)))
                .map(|line| {
                    collects += 1;
                    (line.id, collects - 1)
                })
                .collect();
            for &line in order {
                let Some(statement) = body.statements.get(line) else { continue };
                match &statement.kind {
                    StatementKind::Gather(_, operand) | StatementKind::Until(operand) => {
                        let right = match statement.kind {
                            StatementKind::Until(_) => until,
                            _ => collect_of.get(&statement.id).copied(),
                        };
                        if let Some(right) = right {
                            self.wires_into(graph, flow, body_index, self.reads(operand), End::Right(right), counts, max_terminals)?;
                        }
                    }
                    StatementKind::Binding { targets, value: Rhs::Operand(operand) } if !super::is_constant(operand, self.resolved()) => {
                        // A new name for a wire: no node, the wire goes on under that name (R-4).
                        let Operand::Path(path) = operand else { continue };
                        let Some(start) = self.source(graph, flow, body_index, path.id, counts, max_terminals)? else { continue };
                        let name = cut_text(&path_text(path, self.names)).into_owned();
                        let by_output = self.reads_an_output(flow, path.id);
                        for target in targets.iter() {
                            let (Target::Name(id, bound) | Target::Next(id, bound)) = target else { continue };
                            let def = (body_index, start.from, name.clone(), self.resolved().ty(*id));
                            let second = self.way(&start.way, &name, *id).map(|way| SecondName { family: start.family, way: *way });
                            // What reads the name of an output reads that output (R-2), not the target that binds it.
                            if let (Target::Name(..), Meaning::Value(output)) = (target, self.resolved().of(*id))
                                && flow.outputs.contains_key(&output)
                            {
                                flow.defs.insert(output, def.clone());
                                if path.rest.is_empty() {
                                    flow.roots.insert(output, flow.root(start.def));
                                }
                                flow.second_names.extend(second.clone().map(|second| (output, second)));
                                flow.read_by_line.insert(output, (*bound, start.value));
                                flow.outputs_by_second_name.push(output);
                                flow.by_output.insert(output);
                            }
                            flow.second_names.extend(second.map(|second| (*id, second)));
                            flow.read_by_line.insert(*id, (*bound, start.value));
                            if path.rest.is_empty() {
                                flow.roots.insert(*id, flow.root(start.def));
                            }
                            if by_output {
                                flow.by_output.insert(*id);
                            }
                            match target {
                                Target::Name(..) => {
                                    let undrawn = graph.undrawn_names.get_mut(&body_index);
                                    if let Some(shown) = undrawn.and_then(|names| names.get_mut(self.names.resolve(*bound))) {
                                        // What a notch of this name shows, as `source` makes it.
                                        let notch = self.frame_terminal(name.clone(), def.3, Edge::Notch).terminal;
                                        *shown = (notch.name, notch.unit);
                                    }
                                    flow.define(*id, *bound, def);
                                }
                                _ => {
                                    flow.defs.insert(*id, def);
                                }
                            }
                            self.bind(graph, flow, body_index, target, &start, &name, by_output);
                        }
                    }
                    _ => {
                        let Some(&node) = flow.statement_node.get(&statement.id) else { continue };
                        self.node_wires(graph, flow, body_index, statement, node, counts, max_terminals)?;
                    }
                }
            }
            // What an arm yields.
            if let (Some(owner), Some(number)) = (owner, arm)
                && let StatementKind::Binding { value, .. } = &owner.kind
                && let Some(arm) = value.arms().get(*number)
            {
                for (index, value) in arm.yields.values.iter().enumerate() {
                    self.wires_into(graph, flow, body_index, self.reads(value), End::Right(index), counts, max_terminals)?;
                }
            }
        }
        self.place_notches(graph, flow, &placed, counts, max_terminals)
    }

    /// The entries `input total.k at y` that name a notch (spec 11): the node of the structure, the notch, and the height in hundredths, none
    /// for one that is no coordinate (`LC5005`). Of two for one notch (`LC5007`), the first counts.
    fn notch_entries(&self, flow: &Flow) -> Vec<(usize, PlacedNotch, Option<i64>)> {
        let mut seen = HashSet::new();
        let items = self.file.file.layout.iter().flat_map(|layout| &layout.items);
        items
            .filter_map(|item| {
                let LayoutKind::Notch { y, .. } = &item.kind else { return None };
                let notch = self.resolved().notch(item.id)?;
                let node = *flow.statement_node.get(&notch.structure)?;
                seen.insert((node, notch.value)).then(|| (node, notch, super::coordinate(*y, self.names).map(|y| y * 100)))
            })
            .collect()
    }

    /// The heights that the entries `output scaled.latest at y` give (spec 11), in hundredths, by the node of the structure, then by output. Of two
    /// for one output (`LC5007`), the first counts, whether or not it is a coordinate (`LC5005`).
    pub(super) fn output_entries(&self, flow: &Flow) -> HashMap<usize, HashMap<usize, i64>> {
        let mut seen = HashSet::new();
        let mut found: HashMap<usize, HashMap<usize, i64>> = HashMap::new();
        for item in self.file.file.layout.iter().flat_map(|layout| &layout.items) {
            let LayoutKind::Output { y, .. } = &item.kind else { continue };
            let Some(output) = self.resolved().output_at(item.id) else { continue };
            let Some(&node) = flow.statement_node.get(&output.structure) else { continue };
            if seen.insert((node, output.place))
                && let Some(y) = super::coordinate(*y, self.names)
            {
                found.entry(node).or_default().insert(output.place, y * 100);
            }
        }
        found
    }

    /// The notches that `layout` places, once every line has read what it reads: one that nothing inside reads is made here, its wire
    /// outside with it, and each takes its height.
    fn place_notches(
        &self,
        graph: &mut Graph<'a>,
        flow: &mut Flow,
        placed: &[(usize, PlacedNotch, Option<i64>)],
        counts: &mut Counts,
        max_terminals: u64,
    ) -> Result<(), TooLarge> {
        let mut entered = HashSet::new();
        // As `fmt` writes them, so that the order of the entries moves nothing.
        let mut placed: Vec<&(usize, PlacedNotch, Option<i64>)> = placed.iter().collect();
        placed.sort_by_key(|(node, notch, _)| (*node, flow.defs.get(&notch.value).map(|(_, _, name, _)| name.clone())));
        for &&(node, PlacedNotch { value, read, .. }, y) in &placed {
            let Some(&body) = graph.nodes.get(node).and_then(|found| found.bodies.first()) else { continue };
            // An arm draws nothing for a value that it does not read: its square is on the edge of its structure (notation 5.2).
            let in_an_arm = graph.bodies.get(body).is_some_and(|body| body.arm.is_some());
            if !flow.crossings.contains_key(&(node, value)) {
                self.enter(graph, flow, body, value, if in_an_arm { Last::Edge } else { Last::Body }, counts, max_terminals)?;
                entered.extend(flow.defs.get(&value).map(|(home, ..)| *home));
            }
            let Some(&input) = flow.crossings.get(&(node, value)) else { continue };
            if let Some(y) = y {
                graph.notches_at.entry(node).or_default().insert(input, y);
            }
            if read {
                continue;
            }
            let bound_in = flow.defs.get(&value).map(|(home, ..)| *home);
            if let Some(found) = graph.nodes.get_mut(node) {
                if let Some(terminal) = found.inputs.get_mut(input) {
                    let seldom = terminal.seldom_mut();
                    (seldom.unread, seldom.bound_in) = (true, bound_in);
                }
                if let (Kind::Structure(structure), true) = (&mut found.kind, in_an_arm) {
                    structure.unread.push(input);
                }
            }
            if let Some(&notch) = flow.notches.get(&(body, value))
                && let Some(terminal) = graph.bodies.get_mut(body).and_then(|body| body.left.get_mut(notch))
            {
                let seldom = terminal.terminal.seldom_mut();
                (seldom.unread, seldom.bound_in) = (true, bound_in);
                seldom.enters_as = flow.read_by_line.get(&value).map(|&(bound, _)| self.names.resolve(bound).to_owned());
            }
        }
        // The order of the lines does not count these wires, and the columns go by the order of the nodes.
        for body in entered {
            if let Some(body) = graph.bodies.get_mut(body) {
                put_in_order(body);
            }
        }
        Ok(())
    }

    /// Says of each carry that starts from an outer value and has a reader where a body, from that of its loop down to the reader, binds
    /// another value of the name of that one, that the reader would read it instead (R-3, `structure.inline_carry`). The bodies on that way
    /// are that of the loop and those with a notch of the carry, so one pass over the bodies and one over the notches find them all.
    pub(super) fn carries_hidden(&self, graph: &mut Graph<'a>, walked: &[Walked<'a>], flow: &Flow) {
        /// A carry that is read: its loop, its place among the inputs, its body, its name and that of its initial value.
        struct Started {
            node: usize,
            input: usize,
            body: usize,
            name: Name,
            outer: Name,
        }
        let mut started: HashMap<Id, Started> = HashMap::new();
        for (body, (owner, ..)) in walked.iter().enumerate() {
            let Some(StatementKind::Binding { value, .. }) = owner.map(|owner| &owner.kind) else { continue };
            let Some(node) = graph.bodies.get(body).and_then(|frame| frame.owner) else { continue };
            for (input, clause) in clauses_of(value).iter().enumerate() {
                if let ClauseKind::Carry(carry) = &clause.kind
                    && let Operand::Path(path) = &carry.value
                    && matches!(self.resolved().of(path.id), Meaning::Value(_))
                    && flow.carries_read.contains(&carry.id)
                {
                    started.insert(carry.id, Started { node, input, body, name: carry.name, outer: path.first });
                }
            }
        }
        if started.is_empty() {
            return;
        }
        let outers: HashSet<Name> = started.values().map(|carry| carry.outer).collect();
        // How many values of each of these names a body binds for itself: at its head and by its lines, those that draw no node too.
        let mut bound: HashMap<(usize, Name), usize> = HashMap::new();
        for (body, (owner, arm, lines, _)) in walked.iter().enumerate() {
            let head = owner.iter().flat_map(|owner| head_names(owner, *arm));
            let targets = lines.statements.iter().filter_map(|line| match &line.kind {
                StatementKind::Binding { targets, .. } => Some(targets.iter()),
                _ => None,
            });
            let named = targets.flatten().filter_map(|target| match target {
                Target::Name(_, name) => Some(*name),
                Target::Next(..) | Target::Skip(_) => None,
            });
            for name in head.chain(named).filter(|name| outers.contains(name)) {
                *bound.entry((body, name)).or_default() += 1;
            }
        }
        let binds = |body: usize, name: Name| bound.get(&(body, name)).copied().unwrap_or(0);
        // The carry itself hides nothing from its readers (`carry k = k`).
        let mut hidden: HashSet<Id> =
            started.iter().filter(|(_, carry)| binds(carry.body, carry.outer) > usize::from(carry.name == carry.outer)).map(|(&id, _)| id).collect();
        hidden.extend(
            flow.notches.keys().filter(|(body, def)| started.get(def).is_some_and(|carry| binds(*body, carry.outer) > 0)).map(|(_, def)| *def),
        );
        for carry in hidden.iter().filter_map(|id| started.get(id)) {
            let why = carry_is_no_notch(&self.text(carry.name), NoNotch::Hidden(&self.text(carry.outer)));
            if let Some(input) = graph.nodes.get_mut(carry.node).and_then(|node| node.inputs.get_mut(carry.input)) {
                input.seldom_mut().no_notch = Some(why);
            }
        }
    }

    /// The wires into a node, and from its outputs to the frame when its line binds an output of the function or a
    /// `next`.
    #[allow(clippy::too_many_arguments)]
    fn node_wires(
        &self,
        graph: &mut Graph<'a>,
        flow: &mut Flow,
        body: usize,
        statement: &Statement,
        node: usize,
        counts: &mut Counts,
        max_terminals: u64,
    ) -> Result<(), TooLarge> {
        let reads: Vec<(usize, Vec<(Id, String)>)> = graph
            .nodes
            .get(node)
            .map(|found| found.inputs.iter().enumerate().map(|(index, terminal)| (index, terminal.reads.clone())).collect())
            .unwrap_or_default();
        for (terminal, reads) in reads {
            self.wires_into(graph, flow, body, reads, End::Node { node, terminal }, counts, max_terminals)?;
        }
        // `after:` (R-15): from a value, or from the node of a label.
        let call = match &statement.kind {
            StatementKind::Binding { value: Rhs::Call(call), .. } => Some(call),
            StatementKind::Call(call) => Some(call),
            _ => None,
        };
        for arg in call.iter().flat_map(|call| call.args.iter()) {
            let labcraft_graph::Arg::After { refs, .. } = arg else { continue };
            for reference in refs {
                match reference {
                    OrderRef::Value(operand) => {
                        for (read, name) in self.reads(operand) {
                            if let Some(Start { from, def, .. }) = self.source(graph, flow, body, read, counts, max_terminals)? {
                                let by_output = self.reads_an_output(flow, read);
                                let (to, family) = (End::Order(node), Family::ORDER);
                                push(graph, body, Wire { from, to, family, name, value: def, read: None, way: None, by_output });
                            }
                        }
                    }
                    OrderRef::Label(label) => {
                        let Meaning::Label(id) = self.resolved().of(label.id) else { continue };
                        let Some(&from) = flow.label_node.get(&id) else { continue };
                        let name = format!("#{}", self.text(label.name));
                        if graph.nodes.get(from).is_some_and(|found| found.body == body) {
                            let (from, to, family) = (End::Order(from), End::Order(node), Family::ORDER);
                            push(graph, body, Wire { from, to, family, name, value: id, read: None, way: None, by_output: false });
                        } else {
                            graph.waits_outside.push((node, from, name));
                        }
                    }
                }
            }
        }
        if let StatementKind::Binding { targets, .. } = &statement.kind {
            for (index, target) in targets.iter().enumerate() {
                let family = graph.nodes.get(node).and_then(|found| found.outputs.get(index)).map_or(Family::ERROR, |terminal| terminal.family);
                let name = self.target_text(target);
                let from = End::Node { node, terminal: index };
                let def = match (target, &statement.label) {
                    (Target::Name(id, _), _) => match self.resolved().of(*id) {
                        Meaning::Value(output) => output,
                        _ => *id,
                    },
                    // An output that goes to `next` has no name: its wire starts at the label of the node (spec 11).
                    (Target::Next(..), Some(label)) => label.id,
                    (Target::Next(id, _) | Target::Skip(id), _) => *id,
                };
                let start = Start { from, def, family, way: Way::default(), value: (body, from) };
                self.bind(graph, flow, body, target, &start, &name, false);
            }
        }
        Ok(())
    }

    /// The wires into `to`, an input of a node or a terminal on the right edge of the frame of `body`: one for each of `reads`, with what
    /// stands on it before `to`.
    #[allow(clippy::too_many_arguments)]
    fn wires_into(
        &self,
        graph: &mut Graph<'a>,
        flow: &mut Flow,
        body: usize,
        reads: Vec<(Id, String)>,
        to: End,
        counts: &mut Counts,
        max_terminals: u64,
    ) -> Result<(), TooLarge> {
        for (read, name) in reads {
            if let Some(Start { from, def, family, way, .. }) = self.source(graph, flow, body, read, counts, max_terminals)? {
                let by_output = self.reads_an_output(flow, read);
                let way = self.way(&way, &name, read);
                push(graph, body, Wire { from, to, family, name, value: def, read: Some(read), way, by_output });
            }
        }
        Ok(())
    }

    /// What stands on the wire of what `at` reads or binds, by the path `name`: `before`, which the lines that give that name put on it,
    /// then the fields of the path and the conversion that `check` puts there. None when nothing does.
    fn way(&self, before: &Way, name: &str, at: Id) -> Option<Box<Way>> {
        before.then(name, self.conversions.get(&at).copied()).boxed()
    }

    /// A target that binds an output of the function or a `next`: a wire to the right of the frame.
    #[allow(clippy::too_many_arguments)]
    fn bind(&self, graph: &mut Graph<'a>, flow: &Flow, body: usize, target: &Target, start: &Start, name: &str, by_output: bool) {
        let right = match target {
            Target::Name(id, _) => match self.resolved().of(*id) {
                Meaning::Value(output) => flow.outputs.get(&output).filter(|_| body == 0).copied(),
                _ => None,
            },
            Target::Next(id, _) => match self.resolved().of(*id) {
                Meaning::Value(carry) => flow.nexts.get(&carry).filter(|(at, _)| *at == body).map(|(_, right)| *right),
                _ => None,
            },
            Target::Skip(_) => None,
        };
        // What it binds is where `check` puts a conversion into the output (spec 3.3), shown by a pill (notation 4.2).
        let read = match target {
            Target::Name(id, _) | Target::Next(id, _) => Some(*id),
            Target::Skip(_) => None,
        };
        if let Some(right) = right {
            let way = read.and_then(|read| self.way(&start.way, name, read));
            let (from, to, family) = (start.from, End::Right(right), start.family);
            let name = name.trim_start_matches("next ").to_owned();
            push(graph, body, Wire { from, to, family, name, value: start.def, read, way, by_output });
        }
    }

    /// Whether what `read` reads is an output of the function bound by a second name, as [`Wire::by_output`] says.
    fn reads_an_output(&self, flow: &Flow, read: Id) -> bool {
        matches!(self.resolved().of(read), Meaning::Value(def) | Meaning::ArrayOfValue(def) if flow.by_output.contains(&def))
    }

    /// Where the wire of what `read` reads starts in `body`: where the value is defined, or the notch through which it
    /// enters, made with the wires outside on the first read. `None` when the value has no wire (an error said why).
    fn source(
        &self,
        graph: &mut Graph<'a>,
        flow: &mut Flow,
        body: usize,
        read: Id,
        counts: &mut Counts,
        max_terminals: u64,
    ) -> Result<Option<Start>, TooLarge> {
        let def = match self.resolved().of(read) {
            Meaning::Value(def) | Meaning::ArrayOfValue(def) => def,
            _ => return Ok(None),
        };
        if flow.nexts.contains_key(&def) {
            flow.carries_read.insert(def);
        }
        self.enter(graph, flow, body, def, Last::Body, counts, max_terminals)
    }

    /// Where the wire of the value `def` starts in `body`, as [`Builder::source`] says, `last` telling how far it goes.
    #[allow(clippy::too_many_arguments)]
    fn enter(
        &self,
        graph: &mut Graph<'a>,
        flow: &mut Flow,
        body: usize,
        def: Id,
        last: Last,
        counts: &mut Counts,
        max_terminals: u64,
    ) -> Result<Option<Start>, TooLarge> {
        let Some((defined, end, value, ty)) = flow.defs.get(&def).cloned() else { return Ok(None) };
        let named = super::family(self.types(), &self.checked.libraries, ty, &self.holds);
        let (mut family, mut way) = match flow.second_names.get(&def).cloned() {
            Some(second) => (second.family, second.way),
            None => (named, Way::default()),
        };
        // The bodies from this one up to the one that defines the value.
        let mut chain = vec![body];
        let mut current = body;
        while current != defined {
            let Some(owner) = graph.bodies.get(current).and_then(|frame| frame.owner) else { return Ok(None) };
            let Some(parent) = graph.nodes.get(owner).map(|node| node.body) else { return Ok(None) };
            chain.push(parent);
            current = parent;
        }
        let mut from = end;
        // From the outside in: each frame crossed has an input on its structure and a notch inside.
        for pair in chain.windows(2).rev() {
            let (Some(&inner), Some(&outer)) = (pair.first(), pair.get(1)) else { continue };
            let Some(structure) = graph.bodies.get(inner).and_then(|frame| frame.owner) else { return Ok(None) };
            // The selector of a `match` or a `handle` serves as the notch of its value (notation 5), and so does a terminal of
            // an `events`, a notifier it waits on or the duration of its `timeout` (5.3): no second wire. Each structure
            // indexed once, by the values its inputs on the header read whole, the first input that reads one keeping it: an
            // input that reads a field (`match s.mode`) carries the field, not the value.
            if flow.indexed.insert(structure)
                && let Some(node) = graph.nodes.get(structure)
                && let Kind::Structure(found) = &node.kind
            {
                for (input, terminal) in node.inputs.iter().enumerate().take(found.header_inputs()) {
                    for (id, text) in &terminal.reads {
                        if let Meaning::Value(read) = self.resolved().of(*id)
                            && !text.contains('.')
                            && !flow.placed.contains(&(structure, read))
                        {
                            flow.crossings.entry((structure, read)).or_insert(input);
                        }
                    }
                }
            }
            let input = match flow.crossings.get(&(structure, def)) {
                Some(&input) => input,
                None => {
                    counts.terminals = counts.terminals.saturating_add(1);
                    if counts.terminals > max_terminals {
                        return Err(TooLarge(*counts));
                    }
                    let mut terminal = self.terminal(value.clone(), ty, None, false);
                    if let Some(&(bound, _)) = flow.read_by_line.get(&def) {
                        terminal.seldom_mut().enters_as = Some(self.names.resolve(bound).to_owned());
                    }
                    let Some(node) = graph.nodes.get_mut(structure) else { return Ok(None) };
                    node.inputs.push(terminal);
                    let input = node.inputs.len() - 1;
                    flow.crossings.insert((structure, def), input);
                    let (to, by_output) = (End::Node { node: structure, terminal: input }, flow.by_output.contains(&def));
                    let way = std::mem::take(&mut way).boxed();
                    push(graph, outer, Wire { from, to, family, name: value.clone(), value: def, read: None, way, by_output });
                    input
                }
            };
            // Past the edge, the wire starts again at the notch, which stands for the value of the name read (`m`), with nothing on its way:
            // what stands before `m` is on the wire outside. A selector is such an edge too.
            (family, way) = (named, Way::default());
            if inner == body && last == Last::Edge {
                return Ok(None);
            }
            let notch = match flow.notches.get(&(inner, def)) {
                Some(&notch) => notch,
                None => {
                    // A notch is a terminal too (`LC7002`): an arm of a `match` has its own.
                    counts.terminals = counts.terminals.saturating_add(1);
                    if counts.terminals > max_terminals {
                        return Err(TooLarge(*counts));
                    }
                    let mut terminal = self.frame_terminal(value.clone(), ty, Edge::Notch);
                    terminal.shows = Some(flow.read_by_line.get(&def).map_or((defined, end), |&(_, read)| read));
                    let Some(frame) = graph.bodies.get_mut(inner) else { return Ok(None) };
                    frame.left.push(terminal);
                    let notch = frame.left.len() - 1;
                    let arm = frame.arm.unwrap_or(0);
                    flow.notches.insert((inner, def), notch);
                    flow.arm_notches.entry((structure, input)).or_default().push((arm, notch));
                    notch
                }
            };
            from = End::Left(notch);
        }
        Ok(Some(Start { from, def, family, way, value: (defined, end) }))
    }
}

/// The names that a body of the structure `statement` binds at its head (R-3): the carries and the `in` clauses of a loop, or what the
/// patterns of its arm `arm` bind.
fn head_names(statement: &Statement, arm: Option<usize>) -> Vec<Name> {
    let StatementKind::Binding { value, .. } = &statement.kind else { return Vec::new() };
    let of_a_loop = clauses_of(value).iter().map(|clause| match &clause.kind {
        ClauseKind::Carry(carry) => carry.name,
        ClauseKind::In(clause) => clause.name,
    });
    let arm = arm.and_then(|number| value.arms().get(number));
    of_a_loop.chain(arm.into_iter().flat_map(|arm| arm.patterns()).flat_map(|pattern| pattern.bindings()).map(|binding| binding.name)).collect()
}

/// The clauses of a loop; none for another structure.
fn clauses_of(value: &Rhs) -> &[Clause] {
    match value {
        Rhs::Loop(structure) => &structure.clauses,
        Rhs::For(structure) => &structure.clauses,
        _ => &[],
    }
}

/// The targets of a structure that show a terminal on its right edge: all of them, or none when it gives nothing, whose
/// `_` there read as an output to fill (notation 2.7).
fn shown_targets<'t>(value: &Rhs, targets: &'t [Target]) -> &'t [Target] {
    if matches!(targets, [Target::Skip(_)]) && value.gives_nothing() { &[] } else { targets }
}

fn push(graph: &mut Graph<'_>, body: usize, wire: Wire) {
    if let Some(frame) = graph.bodies.get_mut(body) {
        frame.wires.push(wire);
    }
}

/// The places of the terminals of a frame, from the top, and its error pair (notation 2.1, 5): `err` at the bottom of
/// each edge; for a loop, one list for both edges, a register at one height on each.
pub(super) fn finish_frame(body: &mut BodyOf, owner: Option<StructureKind>) {
    let error = |terminal: &FrameTerminal| terminal.terminal.family == Family::ERROR;
    let named_err = |terminals: &[FrameTerminal]| {
        terminals.iter().position(|terminal| terminal.terminal.name == "err" && error(terminal)).or_else(|| terminals.iter().rposition(error))
    };
    match owner {
        None => {
            let left = body.left.iter().position(|terminal| terminal.terminal.name == "err" && error(terminal));
            let right = named_err(&body.right);
            body.pair = (left, right);
            body.slots = vec![edge_list(body.left.len(), left, true), edge_list(body.right.len(), right, false)];
        }
        Some(StructureKind::Loop | StructureKind::For) => {
            let register = body.left.iter().position(|terminal| terminal.edge == Edge::Register && error(terminal));
            // The registers come first on the right, in the order of the carries.
            let mut next = 0;
            let mut slots = Vec::new();
            let mut last = None;
            for (index, terminal) in body.left.iter().enumerate() {
                match terminal.edge {
                    Edge::Register => {
                        let slot = Slot { left: Some(index), right: Some(next) };
                        next += 1;
                        if Some(index) == register { last = Some(slot) } else { slots.push(slot) }
                    }
                    Edge::In | Edge::Range => slots.push(Slot { left: Some(index), right: None }),
                    _ => {}
                }
            }
            slots.extend(
                body.right
                    .iter()
                    .enumerate()
                    .filter(|(_, terminal)| matches!(terminal.edge, Edge::Collect | Edge::Last))
                    .map(|(index, _)| Slot { left: None, right: Some(index) }),
            );
            slots.extend(
                body.left
                    .iter()
                    .enumerate()
                    .filter(|(_, terminal)| terminal.edge == Edge::Notch)
                    .map(|(index, _)| Slot { left: Some(index), right: None }),
            );
            slots.extend(body.right.iter().position(|terminal| terminal.edge == Edge::Until).map(|index| Slot { left: None, right: Some(index) }));
            slots.extend(last);
            body.pair = (last.and_then(|slot| slot.left), last.and_then(|slot| slot.right));
            body.slots = vec![slots];
        }
        Some(kind @ (StructureKind::Match | StructureKind::Handle | StructureKind::Events)) => {
            let source = if kind == StructureKind::Handle { Edge::Bound } else { Edge::Notch };
            let left = body.left.iter().position(|terminal| terminal.edge == source && error(terminal));
            let right = body.right.iter().position(error);
            body.pair = (left, right);
            body.slots = vec![edge_list(body.left.len(), left, true), edge_list(body.right.len(), right, false)];
        }
    }
}

/// One edge, in order, with its error terminal moved to the bottom.
fn edge_list(count: usize, error: Option<usize>, left: bool) -> Vec<Slot> {
    let slot = |index: usize| if left { Slot { left: Some(index), right: None } } else { Slot { left: None, right: Some(index) } };
    let mut slots: Vec<Slot> = (0..count).filter(|&index| Some(index) != error).map(slot).collect();
    slots.extend(error.map(slot));
    slots
}

/// The terminal of each body that each input of a structure is, and its error pair: the register of an `error` carry;
/// the selector of a `handle`; for a `match`, the outer error that its arms take (notation 2.1).
pub(super) fn structure_pairs(graph: &mut Graph<'_>, flow: &Flow) {
    for index in 0..graph.nodes.len() {
        let Some(node) = graph.nodes.get(index) else { continue };
        let Kind::Structure(structure) = &node.kind else { continue };
        let kind = structure.kind;
        let first_error_output = node.outputs.iter().position(|terminal| terminal.family == Family::ERROR);
        let inputs = node.inputs.len();
        let bodies = node.bodies.clone();
        // The outputs of a loop are the first terminals of its right edge: hollow outside when the line binds one to `_`.
        let ignored: Vec<bool> = if kind.loops() { node.outputs.iter().map(|output| output.ignored).collect() } else { Vec::new() };
        let mut pair = None;
        let inputs_at: Vec<Vec<(usize, usize)>> = match kind {
            // An input of a loop is the terminal of the same index on the left of its body.
            StructureKind::Loop | StructureKind::For => (0..inputs).map(|input| vec![(0, input)]).collect(),
            StructureKind::Match | StructureKind::Handle | StructureKind::Events => {
                (0..inputs).map(|input| flow.arm_notches.get(&(index, input)).cloned().unwrap_or_default()).collect()
            }
        };
        match kind {
            StructureKind::Loop | StructureKind::For => {
                let body = bodies.first().and_then(|body| graph.bodies.get(*body));
                if let Some((Some(left), Some(right))) = body.map(|body| body.pair) {
                    pair = Some((left, right));
                }
            }
            StructureKind::Match | StructureKind::Handle | StructureKind::Events => {
                let entry = if kind == StructureKind::Handle {
                    node.inputs.first().filter(|terminal| terminal.family == Family::ERROR).map(|_| 0)
                } else {
                    (0..inputs).find(|&input| {
                        node.inputs.get(input).is_some_and(|terminal| terminal.family == Family::ERROR)
                            && inputs_at.get(input).is_some_and(|at| {
                                at.iter().any(|&(arm, notch)| {
                                    bodies.get(arm).and_then(|body| graph.bodies.get(*body)).is_some_and(|frame| frame.pair.0 == Some(notch))
                                })
                            })
                    })
                };
                pair = entry.zip(first_error_output);
            }
        }
        let binds =
            || bodies.iter().filter_map(|&body| graph.bodies.get(body)).any(|body| body.left.iter().any(|terminal| terminal.edge == Edge::Bound));
        let within = if kind.loops() { Within::Loop } else { Within::Arm { binds: binds() } };
        if let Some(Node { kind: Kind::Structure(structure), .. }) = graph.nodes.get_mut(index) {
            structure.inputs_at = inputs_at;
            structure.pair = pair;
            structure.within = within;
        }
        for &body in &bodies {
            if let Some(body) = graph.bodies.get_mut(body) {
                body.right
                    .iter_mut()
                    .zip(&ignored)
                    .filter(|(found, _)| found.crosses())
                    .for_each(|(found, &ignored)| found.terminal.ignored = ignored);
                body.left.iter_mut().chain(&mut body.right).for_each(|terminal| terminal.within = within);
            }
        }
    }
}

/// Puts the nodes of a body after those that feed them, each as near its place as that allows; a body that has no such order keeps its own.
fn put_in_order(body: &mut BodyOf) {
    let at: HashMap<usize, usize> = body.nodes.iter().enumerate().map(|(place, &node)| (node, place)).collect();
    let mut after: Vec<Vec<usize>> = vec![Vec::new(); body.nodes.len()];
    let mut before = vec![0usize; body.nodes.len()];
    let mut backwards = false;
    for wire in &body.wires {
        let (End::Node { node: from, .. }, End::Node { node: to, .. }) = (wire.from, wire.to) else { continue };
        let (Some(&from), Some(&to)) = (at.get(&from), at.get(&to)) else { continue };
        backwards |= from > to;
        if let (Some(after), Some(before)) = (after.get_mut(from), before.get_mut(to)) {
            after.push(to);
            *before += 1;
        }
    }
    if !backwards {
        return;
    }
    let mut ready: BinaryHeap<Reverse<usize>> =
        before.iter().enumerate().filter(|(_, count)| **count == 0).map(|(place, _)| Reverse(place)).collect();
    let mut ordered = Vec::with_capacity(body.nodes.len());
    while let Some(Reverse(place)) = ready.pop() {
        ordered.extend(body.nodes.get(place));
        for &next in after.get(place).into_iter().flatten() {
            if let Some(count) = before.get_mut(next) {
                *count -= 1;
                if *count == 0 {
                    ready.push(Reverse(next));
                }
            }
        }
    }
    if ordered.len() == body.nodes.len() {
        body.nodes = ordered;
    }
}
