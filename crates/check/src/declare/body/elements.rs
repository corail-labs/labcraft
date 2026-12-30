//! An element parameter read as a value (`LC2001`, spec 10.1), and the fix, which leaves a program that reads: a call stands alone
//! on its line, never inside another (R-9).

use std::collections::BTreeSet;

use labcraft_format::fresh;
use labcraft_graph::{Body, ClauseKind, Decl, File, Operand, Path, Rhs, Statement, StatementKind, Target as Line};
use labcraft_types::{Code, Edit, Fix, Interner, Name, Position, Span};

use super::{SIGNATURE_BODY, Walker, add_use};

/// A line that starts further right than this gets no fix *(proposed)*: the fix would copy what stands before it, for each mistake.
const WIDEST_INDENT: u32 = 1_000;

impl<'a> Walker<'_, '_, 'a> {
    pub(super) fn element_read_as_a_value(&mut self, path: &Path) {
        self.resolved.misread(path.first, true);
        let name = self.text(path.first);
        let mut edits = self.reads_it_first(path, name);
        if !edits.is_empty() && !self.scope.file.imports.contains_key("ui") {
            edits.extend(add_use(&self.pass.current.sorted_uses, "ui").edits);
        }
        let fixes = if edits.is_empty() { Vec::new() } else { vec![Fix { title: format!("Read `{name}` with `ui.get({name})`"), edits }] };
        let message = format!("`{name}` is an element parameter, not a value: read it with `ui.get({name})`");
        self.say_with(Code::Lc2001, message, path.id, Vec::new(), fixes);
    }

    /// The edits that read the element where `path` reads it as a value: in its place when it is all that its line gives, else on a line
    /// of its own before the reader.
    fn reads_it_first(&mut self, path: &Path, name: &str) -> Vec<Edit> {
        let map = &self.scope.model.source_map;
        let Some(span) = map.span(path.id) else { return Vec::new() };
        let alone = |line: &Statement| matches!(&line.kind, StatementKind::Binding { value: Rhs::Operand(Operand::Path(given)), .. } if given.id == path.id && given.rest.is_empty());
        if self.statement.is_some_and(alone) {
            return vec![Edit { span, text: format!("ui.get({name})") }];
        }
        let Some((line, comments)) = self.line else { return Vec::new() };
        let Some(start) = map.span(line).map(|line| line.start).filter(|start| start.column <= WIDEST_INDENT) else { return Vec::new() };
        let indent = " ".repeat(start.column.saturating_sub(1) as usize);
        let now = self.name_now(path.first, name);
        // The comments over the reader stay with it.
        let (place, text) = match u32::try_from(comments) {
            Ok(comments) if comments > 0 && comments < start.line => {
                (Position { line: start.line - comments, column: 1 }, format!("{indent}{now} = ui.get({name})\n"))
            }
            _ => (start, format!("{now} = ui.get({name})\n{indent}")),
        };
        let mut read = now;
        for field in &path.rest {
            read.push('.');
            read.push_str(self.text(*field));
        }
        vec![Edit { span: Span { start: place, end: place }, text }, Edit { span, text: read }]
    }

    /// Whether this is `ui.get(x)`, where `x` is an input that is a value.
    pub(super) fn value_read_as_an_element(&mut self, path: &Path) -> bool {
        let input = self.values.get(&path.first).filter(|value| value.body == SIGNATURE_BODY && self.outputs.get(&path.first) != Some(&value.id));
        let call = match self.statement.map(|line| &line.kind) {
            Some(StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. }) => call,
            _ => return false,
        };
        let gets = self.text(call.callee.first) == "ui" && matches!(call.callee.rest.as_ref(), [last] if self.text(*last) == "get");
        let misread = input.is_some() && gets && path.rest.is_empty();
        if misread {
            self.resolved.misread(path.first, false);
        }
        misread
    }

    /// The free name of the value read from the element parameter `element`, whose text is `name`: the same at each of its readers.
    fn name_now(&mut self, element: Name, name: &str) -> String {
        if let Some(now) = self.now.get(&element) {
            return now.clone();
        }
        let now = fresh(&format!("{name}_now"), self.names_of_the_function());
        self.now.insert(element, now.clone());
        now
    }

    /// The names that a new value of the function would meet, read once: a file can have many of these mistakes.
    fn names_of_the_function(&mut self) -> &BTreeSet<String> {
        let (file, names): (&'a File, &'a Interner) = (&self.scope.model.file, self.names());
        self.taken.get_or_insert_with(|| {
            let mut found: Vec<Name> = file.uses.iter().map(|line| line.path.first).collect();
            found.extend(file.panel.iter().flat_map(|panel| &panel.items).map(|item| item.name));
            if let Decl::Function(function) = &file.decl {
                found.extend(function.signature.params.iter().map(|param| param.name));
                found.extend(function.signature.outputs.iter().map(|output| output.name));
                bound_in(&function.body, &mut found);
            }
            found.into_iter().map(|name| names.resolve(name).to_owned()).collect()
        })
    }
}

/// The values and the labels of a body, those of the bodies in it included.
fn bound_in(body: &Body, found: &mut Vec<Name>) {
    for line in &body.statements {
        found.extend(line.label.map(|label| label.name));
        let StatementKind::Binding { targets, value } = &line.kind else { continue };
        found.extend(targets.iter().filter_map(|target| match target {
            Line::Name(_, name) => Some(*name),
            Line::Skip(_) | Line::Next(..) => None,
        }));
        for arm in value.arms() {
            found.extend(arm.patterns().flat_map(|pattern| pattern.bindings()).map(|binding| binding.name));
            bound_in(&arm.body, found);
        }
        let (clauses, inner) = match value {
            Rhs::For(each) => (&each.clauses, &each.body),
            Rhs::Loop(repeat) => (&repeat.clauses, &repeat.body),
            _ => continue,
        };
        found.extend(clauses.iter().map(|clause| match &clause.kind {
            ClauseKind::In(clause) => clause.name,
            ClauseKind::Carry(carry) => carry.name,
        }));
        bound_in(inner, found);
    }
}
