//! What a program says that a search of a text looks at (commands.md 6.2, `project.search`): the names that it gives, the
//! functions and the types that its nodes name, its constants and its comments, each with what holds it.
//!
//! A name is where it is given, not where it is read. The walk goes in the order of the text, and recurses on the model, as
//! that of the uses does: the nesting limit bounds it.

use std::collections::HashSet;

use labcraft_graph::{
    Arg, Arm, Attached, Body, Call, Clause, ClauseKind, Comment, Constant, Decl, Function, Id, Operand, OrderRef, Path, Pattern, Rhs, Signature,
    Statement, StatementKind, StructLit, Target, TypeExpr,
};
use labcraft_types::{Interner, Name, Position};

use super::{Holder, LineNames, Use, holder_of_line, use_of};
use crate::{Checked, CheckedFile, Meaning};

/// One thing that a program says.
#[derive(Clone, Copy, Debug)]
pub enum Said<'a> {
    /// A name that it gives: of its function or its type, a value, a label, a terminal, an element, a field, a variant.
    Name(Name),
    /// The function that a node calls, or the type that it builds, as the file writes it.
    Callee(&'a Path),
    /// A constant whole, an array included when nothing in it reads a value.
    Constant(&'a Operand),
    /// A pattern that is a constant: `3..=5`, `code -1073807339 (err)`.
    Pattern(&'a Pattern),
    /// A comment, `//` or `///`.
    Comment(&'a Comment),
}

/// What the caller of [`Checked::words`] says of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    No,
    Yes,
    /// Neither this one nor those after it.
    Stop,
}

/// One that was wanted.
#[derive(Clone, Debug)]
pub struct Word<'a> {
    pub said: Said<'a>,
    /// What holds it, with its line and its text.
    pub holder: Use,
    /// Where it starts; none for a comment, whose place the model does not keep.
    pub at: Option<Position>,
    /// The arm that says it, by its rank, when what holds it is the structure of that arm: a value that it yields, its pattern.
    pub arm: Option<usize>,
}

impl Checked {
    /// What the file at this index says and `wanted` takes, in the order of the text. The names that one line gives to one
    /// node, its label and the function that it calls are one: the first of them that is wanted.
    pub fn words<'a>(&'a self, names: &'a Interner, file: usize, wanted: &mut dyn FnMut(Said<'a>) -> Wanted) -> Vec<Word<'a>> {
        let (Some(found), Ok(index)) = (self.files.get(file), u32::try_from(file)) else { return Vec::new() };
        let mut walk =
            Walk { names, index, file: found, line_names: None, wanted, named: HashSet::new(), arm: None, stopped: false, words: Vec::new() };
        walk.whole();
        walk.words
    }
}

struct Walk<'a, 'w> {
    names: &'a Interner,
    index: u32,
    file: &'a CheckedFile,
    line_names: Option<LineNames>,
    wanted: &'w mut dyn FnMut(Said<'a>) -> Wanted,
    /// What holds a name taken, and the line of that name.
    named: HashSet<(Id, u32)>,
    /// The structure of the arm being read, and the rank of that arm.
    arm: Option<(Id, usize)>,
    stopped: bool,
    words: Vec<Word<'a>>,
}

impl<'a> Walk<'a, '_> {
    fn say(&mut self, said: Said<'a>, at: Option<Id>, holder: Holder<'a>) {
        if self.stopped {
            return;
        }
        let is_name = matches!(said, Said::Name(_) | Said::Callee(_));
        let at = at.and_then(|at| self.file.source_map.span(at)).map(|span| span.start);
        let line = at.map_or(0, |at| at.line);
        if is_name && self.named.contains(&(holder.id(), line)) {
            return;
        }
        match (self.wanted)(said) {
            Wanted::No => {}
            Wanted::Stop => self.stopped = true,
            Wanted::Yes => {
                if is_name {
                    self.named.insert((holder.id(), line));
                }
                let arm = self.arm.filter(|(structure, _)| matches!(holder, Holder::Node(node) if node.id == *structure)).map(|(_, rank)| rank);
                let holder = use_of(self.names, self.index, self.file, &mut self.line_names, holder);
                self.words.push(Word { said, holder, at, arm });
            }
        }
    }

    fn name(&mut self, name: Name, at: Id, holder: Holder<'a>) {
        self.say(Said::Name(name), Some(at), holder);
    }

    fn comments(&mut self, comments: impl IntoIterator<Item = &'a Comment>, holder: Holder<'a>) {
        for comment in comments {
            self.say(Said::Comment(comment), None, holder);
        }
    }

    fn whole(&mut self) {
        let file = &self.file.file;
        let whole = match &file.decl {
            Decl::Function(function) => Holder::Function(function.id),
            Decl::Extern(function) => Holder::Function(function.id),
            Decl::Type(declared) => Holder::Type(declared.id),
        };
        self.comments(&file.header_comment, whole);
        self.comments(&file.use_comments, whole);
        self.comments(file.uses.iter().filter_map(|used| used.line.as_ref()), whole);
        match &file.decl {
            Decl::Function(function) => self.function(function, whole),
            Decl::Extern(function) => {
                self.comments(&function.comments.before, whole);
                self.name(function.name, function.id, whole);
                self.args(&function.args, whole);
                self.signature(&function.signature, whole);
                self.comments(function.comments.line.as_deref(), whole);
            }
            Decl::Type(declared) => {
                self.comments(&declared.comments.before, whole);
                self.name(declared.name, declared.id, whole);
                self.type_expr(&declared.ty, whole);
                self.comments(declared.comments.line.as_deref(), whole);
            }
        }
        if let Some(panel) = &file.panel {
            self.comments(&panel.comments.before, whole);
            for item in &panel.items {
                let element = Holder::Element(item.id, item.name);
                self.attached(&item.comments, element, |walk| {
                    walk.name(item.name, item.id, element);
                    walk.args(item.args.as_deref().unwrap_or_default(), element);
                });
            }
            self.comments(&panel.end, whole);
            self.comments(panel.comments.line.as_deref(), whole);
        }
        // What the other sections say in comments is of the whole.
        if let Some(layout) = &file.layout {
            self.section(&layout.comments, layout.items.iter().map(|item| &item.comments), &layout.end, whole);
        }
        if let Some(terminals) = &file.terminals {
            self.section(&terminals.comments, terminals.items.iter().map(|item| &item.comments), &terminals.end, whole);
        }
        if let Some(outline) = &file.outline {
            self.section(&outline.comments, outline.items.iter().map(|item| &item.comments), &outline.end, whole);
        }
        if let Some(icon) = &file.icon {
            self.section(&icon.comments, icon.items.iter().map(|item| &item.comments), &icon.end, whole);
        }
        self.comments(&file.end, whole);
    }

    fn section(&mut self, own: &'a Attached, items: impl Iterator<Item = &'a Attached>, end: &'a [Comment], whole: Holder<'a>) {
        self.comments(&own.before, whole);
        for item in items {
            self.attached(item, whole, |_| {});
        }
        self.comments(end, whole);
        self.comments(own.line.as_deref(), whole);
    }

    /// The comments of an item around what it says.
    fn attached(&mut self, comments: &'a Attached, holder: Holder<'a>, inside: impl FnOnce(&mut Self)) {
        self.comments(&comments.before, holder);
        inside(self);
        self.comments(comments.line.as_deref(), holder);
    }

    fn function(&mut self, function: &'a Function, whole: Holder<'a>) {
        self.comments(&function.comments.before, whole);
        self.name(function.name, function.id, whole);
        self.signature(&function.signature, whole);
        self.comments(&function.open, whole);
        self.body(&function.body, None, whole);
        self.comments(function.comments.line.as_deref(), whole);
    }

    fn signature(&mut self, signature: &'a Signature, whole: Holder<'a>) {
        for param in &signature.params {
            let input = Holder::Input(param.id, param.name);
            self.attached(&param.comments, input, |walk| {
                walk.name(param.name, param.id, input);
                match &param.default {
                    Some(Constant::Operand(operand)) => walk.operand(operand, input),
                    Some(Constant::Call(call)) => walk.call(call, input),
                    Some(Constant::Struct(literal)) => walk.construction(literal, input),
                    None => {}
                }
            });
        }
        self.comments(&signature.params_end, whole);
        for output in &signature.outputs {
            let holder = Holder::Output(output.id, output.name);
            self.attached(&output.comments, holder, |walk| walk.name(output.name, output.id, holder));
        }
        self.comments(&signature.outputs_end, whole);
    }

    /// The fields and the variants that a declaration gives.
    fn type_expr(&mut self, ty: &'a TypeExpr, whole: Holder<'a>) {
        match ty {
            TypeExpr::Struct(structure) => {
                for field in &structure.fields {
                    self.attached(&field.comments, whole, |walk| {
                        walk.name(field.name, field.id, whole);
                        walk.type_expr(&field.ty, whole);
                    });
                }
                self.comments(&structure.end, whole);
            }
            TypeExpr::Enum(enumeration) => {
                for variant in &enumeration.variants {
                    self.attached(&variant.comments, whole, |walk| walk.name(variant.name, variant.id, whole));
                }
                self.comments(&enumeration.end, whole);
            }
            TypeExpr::Named(_) | TypeExpr::Array(_) | TypeExpr::Fn(_) => {}
        }
    }

    /// `structure`: the statement of the structure that holds this body, which holds what no node of it does.
    fn body(&mut self, body: &'a Body, structure: Option<&'a Statement>, whole: Holder<'a>) {
        for statement in &body.statements {
            if self.stopped {
                return;
            }
            let outer = Holder::Node(structure.unwrap_or(statement));
            let holder = match &statement.kind {
                StatementKind::Call(_) => Holder::Node(statement),
                StatementKind::Gather(..) | StatementKind::Until(_) => outer,
                StatementKind::Binding { targets, value: Rhs::Operand(operand) } => {
                    holder_of_line(self.file, targets, operand, Holder::Node(statement), outer)
                }
                StatementKind::Binding { .. } => Holder::Node(statement),
            };
            self.attached(&statement.comments, holder, |walk| {
                if let Some(label) = statement.label {
                    walk.name(label.name, label.id, holder);
                }
                match &statement.kind {
                    StatementKind::Call(call) => walk.call(call, holder),
                    StatementKind::Gather(_, operand) | StatementKind::Until(operand) => walk.operand(operand, holder),
                    StatementKind::Binding { targets, value } => {
                        for target in targets {
                            // The signature gives the name of an output already, and the clause that of a carry.
                            if let Target::Name(id, name) = target
                                && !matches!(holder, Holder::Output(..))
                            {
                                walk.name(*name, *id, holder);
                            }
                        }
                        walk.value(value, statement, holder, whole);
                    }
                }
            });
        }
        self.comments(&body.end, structure.map_or(whole, Holder::Node));
    }

    fn value(&mut self, value: &'a Rhs, statement: &'a Statement, holder: Holder<'a>, whole: Holder<'a>) {
        match value {
            Rhs::Call(call) => self.call(call, holder),
            Rhs::Struct(literal) => self.construction(literal, holder),
            Rhs::Operand(operand) => self.operand(operand, holder),
            Rhs::Match(branching) | Rhs::Handle(branching) => {
                self.operand(&branching.selector, holder);
                self.comments(&branching.open, holder);
                self.arms(&branching.arms, statement, whole);
                self.comments(&branching.end, holder);
            }
            Rhs::Events(events) => {
                self.comments(&events.open, holder);
                self.arms(&events.arms, statement, whole);
                self.comments(&events.end, holder);
            }
            Rhs::For(each) => {
                self.clauses(&each.clauses, holder);
                self.comments(&each.clauses_end, holder);
                self.comments(&each.open, holder);
                self.body(&each.body, Some(statement), whole);
            }
            Rhs::Loop(repeat) => {
                self.clauses(&repeat.clauses, holder);
                self.comments(&repeat.clauses_end, holder);
                self.comments(&repeat.open, holder);
                self.body(&repeat.body, Some(statement), whole);
            }
        }
    }

    fn arms(&mut self, arms: &'a [Arm], statement: &'a Statement, whole: Holder<'a>) {
        let holder = Holder::Node(statement);
        let around = self.arm;
        for (rank, arm) in arms.iter().enumerate() {
            self.arm = Some((statement.id, rank));
            self.attached(&arm.comments, holder, |walk| {
                for pattern in arm.patterns() {
                    walk.pattern(pattern, holder);
                }
                walk.comments(&arm.open, holder);
                walk.body(&arm.body, Some(statement), whole);
                walk.attached(&arm.yields.comments, holder, |walk| {
                    for value in &arm.yields.values {
                        walk.operand(value, holder);
                    }
                });
            });
        }
        self.arm = around;
    }

    fn pattern(&mut self, pattern: &'a Pattern, holder: Holder<'a>) {
        match pattern {
            Pattern::Literal(operand) | Pattern::Timeout { duration: operand, .. } => self.operand(operand, holder),
            Pattern::Range { id, .. } | Pattern::Code { id, .. } | Pattern::Variant { id, .. } | Pattern::Category { id, .. } => {
                self.say(Said::Pattern(pattern), Some(*id), holder);
            }
            Pattern::Wildcard { .. } | Pattern::Ok { .. } | Pattern::Source { .. } => {}
        }
        for binding in pattern.bindings() {
            self.name(binding.name, binding.id, holder);
        }
    }

    fn clauses(&mut self, clauses: &'a [Clause], holder: Holder<'a>) {
        for clause in clauses {
            self.attached(&clause.comments, holder, |walk| match &clause.kind {
                ClauseKind::In(each) => {
                    walk.name(each.name, each.id, holder);
                    walk.operand(&each.source, holder);
                    if let Some(end) = &each.end {
                        walk.operand(end, holder);
                    }
                }
                ClauseKind::Carry(carry) => {
                    walk.name(carry.name, carry.id, holder);
                    walk.operand(&carry.value, holder);
                }
            });
        }
    }

    fn call(&mut self, call: &'a Call, holder: Holder<'a>) {
        self.say(Said::Callee(&call.callee), Some(call.callee.id), holder);
        self.args(&call.args, holder);
    }

    fn construction(&mut self, literal: &'a StructLit, holder: Holder<'a>) {
        self.say(Said::Callee(&literal.path), Some(literal.path.id), holder);
        for field in &literal.fields {
            self.operand(&field.value, holder);
        }
    }

    fn args(&mut self, args: &'a [Arg], holder: Holder<'a>) {
        for arg in args {
            match arg {
                Arg::Value { value, .. } => self.operand(value, holder),
                Arg::After { refs, .. } => {
                    for order in refs {
                        if let OrderRef::Value(operand) = order {
                            self.operand(operand, holder);
                        }
                    }
                }
            }
        }
    }

    fn operand(&mut self, operand: &'a Operand, holder: Holder<'a>) {
        let mut reading = HashSet::new();
        self.reads(operand, &mut reading);
        self.constants(operand, &reading, holder);
    }

    /// The constants of `operand`: whole, or one by one in an array of `reading`.
    fn constants(&mut self, operand: &'a Operand, reading: &HashSet<Id>, holder: Holder<'a>) {
        match operand {
            Operand::Array(id, values) if reading.contains(id) => {
                for value in values {
                    self.constants(value, reading, holder);
                }
            }
            Operand::Array(..) => self.say(Said::Constant(operand), Some(operand.id()), holder),
            _ if self.reads(operand, &mut HashSet::new()) => {}
            _ => self.say(Said::Constant(operand), Some(operand.id()), holder),
        }
    }

    /// Whether the diagram shows no constant there: a value read, or a hole. The arrays that hold one are added to `reading`, so
    /// that each value is looked at once, however deep the arrays nest.
    fn reads(&self, operand: &Operand, reading: &mut HashSet<Id>) -> bool {
        match operand {
            Operand::Path(path) => !matches!(
                self.file.resolved.of(path.id),
                Meaning::Variant { .. } | Meaning::Function { .. } | Meaning::Primitive { .. } | Meaning::Category
            ),
            Operand::Bracket(id, _) => matches!(self.file.resolved.of(*id), Meaning::ArrayOfValue(_)),
            Operand::Hole(_) => true,
            Operand::Array(id, values) => {
                let mut any = false;
                for value in values {
                    any |= self.reads(value, reading);
                }
                if any {
                    reading.insert(*id);
                }
                any
            }
            _ => false,
        }
    }
}
