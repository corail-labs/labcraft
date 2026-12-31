//! One file being edited: its model in canonical form, the names it interns, and the way back to text.

use std::cell::{OnceCell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use labcraft_format::{canonicalize, format, read};
use labcraft_graph::{Decl, File, Function, Id, SourceMap};
use labcraft_types::{Interner, Limits, Name, Report};

use crate::notches::NotchOf;
use crate::outputs::OutputOf;
use crate::scope::{self, Loc};
use crate::{Callable, EditError, Input, Judge};

#[derive(Clone)]
pub(crate) struct Edit {
    pub path: String,
    /// The text as it was given, before the operation.
    pub original: String,
    pub names: Interner,
    pub file: File,
    /// The line where each statement starts in the text as it was given, by its place, for a node named `@N` (commands.md
    /// 9.2), a line of that text as the drawing and the diagnostics count it. Canonical form renumbers the ids, so the
    /// lines are read before it, and kept only when it moved no statement: a place then names the same statement in
    /// both. Empty otherwise, and `@N` names nothing.
    pub lines: HashMap<Loc, u32>,
    /// The layout node whose occupied input was replaced, for the route comparison after the edit.
    pub replaced_input_of: Option<Loc>,
    /// The points of routes that the command copied, to give each place of a value an entry of its own (commands.md 9.1).
    pub points_copied: usize,
    /// What the entries of the notches named in the text as it was given ([`crate::notches::follow`]).
    pub notches: HashMap<Id, NotchOf>,
    /// What the entries of the outputs of structures named there ([`crate::outputs::follow`]).
    pub outputs: HashMap<Id, OutputOf>,
    /// The first id that the file, as it was given, does not use: what the operation adds has it or a later one.
    pub first_new: Id,
    /// The next new id, past those of the file, so that an id names one thing from the start of the operation to its end; the text
    /// is read again at the end.
    next: Id,
    limits: Limits,
    /// What [`Edit::inputs_apart`] was told of each callee.
    apart: RefCell<HashMap<String, Option<Rc<Inputs>>>>,
    /// What [`Edit::refused_types`] was told.
    refused_types: OnceCell<BTreeSet<String>>,
}

/// The inputs of a callee in order, and the place of each by its name, the first of a name.
pub(crate) struct Inputs {
    pub list: Vec<Input>,
    pub places: HashMap<String, usize>,
}

impl Inputs {
    pub fn of(list: Vec<Input>) -> Inputs {
        let mut places = HashMap::with_capacity(list.len());
        for (at, input) in list.iter().enumerate() {
            places.entry(input.name.clone()).or_insert(at);
        }
        Inputs { list, places }
    }
}

/// What tells a statement from another: its kind, its label, the values it binds.
type Shape = (std::mem::Discriminant<labcraft_graph::StatementKind>, Option<Name>, Vec<Name>);

/// Each statement of the function of `file` by its place, with its line in `map` when one is given, and its shape.
fn shapes(file: &File, map: Option<&SourceMap>) -> Vec<(Loc, Option<u32>, Shape)> {
    let Decl::Function(function) = &file.decl else { return Vec::new() };
    scope::all(function)
        .into_iter()
        .filter_map(|loc| {
            let statement = scope::statement(function, &loc)?;
            let line = map.and_then(|map| map.span(statement.id)).map(|span| span.start.line);
            let shape = (std::mem::discriminant(&statement.kind), statement.label.map(|label| label.name), scope::targets(statement));
            Some((loc, line, shape))
        })
        .collect()
}

impl Edit {
    /// Reads the file and puts it in canonical form. A text that does not parse cannot be edited as a graph
    /// (`file.unparsed`), and a file that holds no function body has nothing a command of 6.7 edits.
    pub fn read(path: &str, text: &str, limits: &Limits) -> Result<Edit, EditError> {
        let mut edit = Edit::read_any(path, text, limits, "it cannot be edited")?;
        let Some(function) = edit.function() else {
            return Err(EditError::invalid("file", format!("`{path}` holds no function with a body")));
        };
        (edit.notches, edit.outputs) = (crate::notches::named(&edit, function), crate::outputs::named(&edit, function));
        Ok(edit)
    }

    /// As [`Edit::read`], for the commands that edit a type (commands.md 6.7, `type.*`).
    pub fn read_type(path: &str, text: &str, limits: &Limits) -> Result<Edit, EditError> {
        Edit::read_type_or(path, text, limits, "it cannot be edited")
    }

    /// As [`Edit::read_type`]; `so` says what a text that does not parse prevents.
    pub fn read_type_or(path: &str, text: &str, limits: &Limits, so: &str) -> Result<Edit, EditError> {
        let edit = Edit::read_any(path, text, limits, so)?;
        if !matches!(edit.file.decl, Decl::Type(_)) {
            return Err(EditError::invalid("file", format!("`{path}` holds no type")));
        }
        Ok(edit)
    }

    fn read_any(path: &str, text: &str, limits: &Limits, so: &str) -> Result<Edit, EditError> {
        let limits = limits.clone();
        let mut names = Interner::new();
        let reading = read(text.as_bytes(), &mut names, &limits);
        let Some(file) = reading.file else {
            let why = reading.report.diagnostics().first().map(|diagnostic| diagnostic.message.clone()).unwrap_or_default();
            return Err(EditError::new("file.unparsed", format!("`{path}` does not parse, so {so}: {why}")).of("file"));
        };
        let before = shapes(&file, Some(&reading.source_map));
        let mut changes = Report::for_limits(&limits);
        let mut file = canonicalize(file, &reading.source_map, &mut names, &mut changes);
        let next = file.renumber();
        let after = shapes(&file, None);
        let same = before.len() == after.len() && before.iter().zip(&after).all(|(a, b)| a.0 == b.0 && a.2 == b.2);
        let lines = if same { before.into_iter().filter_map(|(loc, line, _)| Some((loc, line?))).collect() } else { HashMap::new() };
        Ok(Edit {
            path: path.to_owned(),
            original: text.to_owned(),
            names,
            file,
            lines,
            replaced_input_of: None,
            points_copied: 0,
            notches: HashMap::new(),
            outputs: HashMap::new(),
            first_new: next,
            next,
            limits,
            apart: RefCell::default(),
            refused_types: OnceCell::new(),
        })
    }

    /// Another file of the same path, made of the names of this one: the text that `fragment.copy` gives. It has no text
    /// as given, so no line names a node in it.
    pub fn derived(&self, file: File) -> Edit {
        Edit {
            path: self.path.clone(),
            original: String::new(),
            names: self.names.clone(),
            file,
            lines: HashMap::new(),
            replaced_input_of: None,
            points_copied: 0,
            notches: self.notches.clone(),
            outputs: self.outputs.clone(),
            first_new: self.first_new,
            next: self.next,
            limits: self.limits.clone(),
            apart: self.apart.clone(),
            refused_types: self.refused_types.clone(),
        }
    }

    /// The inputs of what `call` names, when one of them takes a unit, a category or an element; none for any other callee.
    /// `ask` asks the judge, once for each callee for this question: one answer can take a check of the whole project.
    pub fn inputs_apart(&self, call: String, ask: impl FnOnce() -> Option<Callable>) -> Option<Rc<Inputs>> {
        if let Some(known) = self.apart.borrow().get(&call) {
            return known.clone();
        }
        let list = ask().map(|callable| callable.inputs).filter(|list| list.iter().any(Input::takes_no_value));
        let found = list.map(|list| Rc::new(Inputs::of(list)));
        self.apart.borrow_mut().insert(call, found.clone());
        found
    }

    /// The types of the library of the file whose name R-1 refuses to a value ([`Judge::refused_types`]), asked once: a command
    /// can give many names, in a library of many types.
    pub fn refused_types(&self, judge: &dyn Judge) -> &BTreeSet<String> {
        self.refused_types.get_or_init(|| judge.refused_types(&self.path))
    }

    pub fn function(&self) -> Option<&Function> {
        match &self.file.decl {
            Decl::Function(function) => Some(function),
            Decl::Extern(_) | Decl::Type(_) => None,
        }
    }

    pub fn function_mut(&mut self) -> Option<&mut Function> {
        match &mut self.file.decl {
            Decl::Function(function) => Some(function),
            Decl::Extern(_) | Decl::Type(_) => None,
        }
    }

    /// The function, which `read` made sure of.
    pub fn body_function(&self) -> Result<&Function, EditError> {
        self.function().ok_or_else(|| EditError::internal("the file lost its function"))
    }

    pub fn body_function_mut(&mut self) -> Result<&mut Function, EditError> {
        self.function_mut().ok_or_else(|| EditError::internal("the file lost its function"))
    }

    pub fn intern(&mut self, text: &str) -> Name {
        self.names.intern(text)
    }

    pub fn text(&self, name: Name) -> &str {
        self.names.resolve(name)
    }

    /// Gives new ids to all of `file`, a text read with the names of this one: what the operation takes of it into this file is then none of
    /// the things that were there.
    pub fn adopt(&mut self, file: &mut File) {
        self.next = file.renumber_from(self.next);
    }

    /// A new id, for what the operation adds.
    pub fn id(&mut self) -> Id {
        let id = self.next;
        self.next = id.next();
        id
    }

    /// How many places the file has, its entries included, as its ids number them, with those that the operation added.
    pub fn size(&self) -> usize {
        self.next.index()
    }

    /// The text of the model in canonical form, read again: what the operation would write.
    pub fn render(&self) -> Result<String, EditError> {
        let written = labcraft_format::write(&self.file, &self.names, &self.limits).map_err(|_| {
            EditError::new("file.too_large", format!("`{}` would be over the limit of {} bytes", self.path, self.limits.max_file_size))
        })?;
        let mut names = Interner::new();
        let formatted = format(written.as_bytes(), &mut names, &self.limits);
        match formatted.text {
            Some(text) => Ok(text),
            None => {
                let why = formatted.report.diagnostics().first().map(|diagnostic| diagnostic.message.clone()).unwrap_or_default();
                Err(EditError::internal(format!("the edited text of `{}` does not read again: {why}", self.path)))
            }
        }
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    pub fn finish(mut self) -> Result<String, EditError> {
        crate::notches::follow(&mut self)?;
        self.render()
    }
}
