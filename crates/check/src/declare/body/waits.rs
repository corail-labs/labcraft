//! `LC4010` (spec 8.1; `docs/architecture.md` 14.3): a wait for another loop in a function marked `atomic`, in its body or in a
//! function written in LabCraft that it calls, at any depth, whatever its timeout.
//!
//! Once the bodies are resolved, each function written in LabCraft gets the property "can wait": its body holds a waiting
//! primitive or an `events`, or it calls a function that can wait. It is found by one walk back over the calls from the functions that wait, so
//! a cycle of calls ends and each function keeps its shortest way to a wait; a call through a reference (`core.call`) adds
//! nothing, since `check` does not know what it designates. Then each `atomic` function is said at each wait of its body and at
//! each call of its body to a function that can wait: where it is fixed, and in the file that a run reaches only through it.
//!
//! The bodies of the dependencies are only resolved for a run: `check` of a folder follows its own calls, and a run follows
//! them all, the diagnostic of an `atomic` function of a dependency kept apart for the run that reaches it, as any other of its
//! bodies.

use std::collections::{HashMap, VecDeque};

use labcraft_graph::{Body, Call, Decl, Id, Rhs, SourceMap, Statement, StatementKind};
use labcraft_types::{Code, Diagnostic, MAX_TEXT, Name, Related, cut_text};

use super::super::Pass;
use super::node_of;
use crate::load::at;
use crate::primitives::{Primitive, primitive};
use crate::resolved::{Meaning, Resolved};

/// The functions that the chain of a message names at most; past them, its middle is left out, and more of it when the names are
/// long, so that the message keeps within the 200 characters of a report (`fit`).
const CHAIN_SHOWN: usize = 6;

/// A function written in LabCraft, with what its body waits on and what it calls.
struct Written<'a> {
    library: usize,
    name: Name,
    shown: &'a str,
    source_map: &'a SourceMap,
    /// Each wait of its body, in the order of the text: its line, the id of its call or of its `events`, and what waits.
    waits: Vec<(&'a Statement, Id, Waiting)>,
    /// Each call of a function that has a body here, in the order of the text: that function, the line and the id of the call.
    calls: Vec<(usize, &'a Statement, Id)>,
}

/// The shortest way of a function that can wait to a wait: the function it calls next and the call, none when its own body
/// waits; how many calls it takes; the function whose body waits at its end, and the one before it, so that a message names
/// the ends of a long chain without walking it.
#[derive(Clone, Copy)]
struct Toward {
    next: Option<(usize, Id)>,
    depth: usize,
    end: usize,
    before_end: Option<usize>,
}

impl<'a> Pass<'a> {
    /// `LC4010` for each function that the manifests mark rightly `atomic` (`judge_atomic`), by library and name: once per
    /// wait of its body, at the wait, and once per call of its body to a function that can wait, at the call, the wait it
    /// reaches first in `related`.
    pub(super) fn judge_waits(&mut self, all: &[Vec<Resolved>], atomic: &[(usize, Name)]) {
        if atomic.is_empty() {
            return;
        }
        let (functions, index) = self.written(all);
        let toward = toward(&functions);
        let mut sources: Vec<usize> =
            atomic.iter().filter_map(|key| index.get(key).copied()).filter(|at| matches!(toward.get(*at), Some(Some(_)))).collect();
        // The functions are already in the order of their libraries and of their paths.
        sources.sort_unstable();
        sources.dedup();
        for source in sources {
            let Some(function) = functions.get(source) else { continue };
            // An `atomic` function of a dependency is said apart, to the run that reaches it, as any other diagnostic of its bodies.
            let apart = self.loaded.get(function.library).is_some_and(|library| !library.checked);
            let report = apart.then(|| self.set_aside(function.library));
            for &(statement, id, waiting) in &function.waits {
                self.say_wait(&functions, &toward, source, statement, id, Reaches::Wait(waiting));
            }
            for &(callee, statement, id) in &function.calls {
                if matches!(toward.get(callee), Some(Some(_))) {
                    self.say_wait(&functions, &toward, source, statement, id, Reaches::Through(callee));
                }
            }
            if let Some(report) = report {
                self.set_aside_back(function.library, report);
            }
        }
    }

    fn say_wait(&mut self, functions: &[Written<'a>], toward: &[Option<Toward>], source: usize, statement: &Statement, id: Id, reaches: Reaches) {
        let Some(function) = functions.get(source) else { return };
        // A report that only counts by now needs no message: a function can hold millions of calls.
        let start = || function.source_map.span(id).map(|span| span.start);
        let counted = self.reports.get_mut(function.library).is_some_and(|report| report.count_only(Code::Lc4010, function.shown, start));
        if !counted && let Some(mut diagnostic) = self.wait_diagnostic(functions, toward, source, id, reaches) {
            diagnostic.function = Some(cut_text(self.names.resolve(function.name)).into_owned());
            diagnostic.node = Some(node_of(statement, self.names));
            self.push(function.library, diagnostic);
        }
    }

    /// The diagnostic of one wait or one call of the `atomic` function `source`: the chain of calls in its message, the wait it
    /// reaches in `related`.
    fn wait_diagnostic(&self, functions: &[Written<'a>], toward: &[Option<Toward>], source: usize, id: Id, reaches: Reaches) -> Option<Diagnostic> {
        let function = functions.get(source)?;
        let names = self.names;
        let shown = |position: usize| -> String {
            functions.get(position).map_or_else(String::new, |other| {
                let name = cut_text(names.resolve(other.name));
                let library = self.loaded.get(other.library).map_or("", crate::load::Library::names_itself);
                if other.library == function.library || library.is_empty() { format!("`{name}`") } else { format!("`{}.{name}`", cut_text(library)) }
            })
        };
        let callee = match reaches {
            Reaches::Wait(waiting) => {
                let message = format!(
                    "{} is marked `atomic` and waits here for another loop ({}), which it never may, whatever the timeout (8.1)",
                    shown(source),
                    waiting.text()
                );
                return Some(at(Code::Lc4010, message, function.shown, function.source_map, id));
            }
            Reaches::Through(callee) => callee,
        };
        let way = (*toward.get(callee)?)?;
        let end = functions.get(way.end)?;
        let &(_, wait, waiting) = end.waits.first()?;
        // The functions from the one called to the one that waits: all of them when they are few; else the first three, `…` and
        // the last two, which `Toward` keeps, so that a long chain costs no more than a short one. The waiting primitive ends it.
        let length = way.depth.saturating_add(1);
        let head = if length > CHAIN_SHOWN { CHAIN_SHOWN / 2 } else { length };
        let mut texts = Vec::with_capacity(CHAIN_SHOWN.saturating_add(2));
        let mut current = Some(callee);
        while let Some(position) = current.filter(|_| texts.len() < head) {
            texts.push(shown(position));
            current = toward.get(position).copied().flatten().and_then(|step| step.next).map(|(next, _)| next);
        }
        if length > CHAIN_SHOWN {
            texts.push(GAP.to_owned());
            texts.extend(way.before_end.into_iter().chain(std::iter::once(way.end)).map(shown));
        }
        texts.push(waiting.text());
        let lead = format!("{} is marked `atomic` and reaches by this call a wait for another loop, whatever the timeout (8.1): ", shown(source));
        let chain = fit(texts, MAX_TEXT.saturating_sub(lead.chars().count()));
        let message = format!("{lead}{chain}");
        let mut diagnostic = at(Code::Lc4010, message, function.shown, function.source_map, id);
        diagnostic.related = vec![Related {
            message: format!("the wait for another loop that `{}` reaches", cut_text(names.resolve(function.name))),
            file: end.shown.to_owned(),
            span: end.source_map.span(wait),
        }];
        Some(diagnostic)
    }

    /// The functions written in LabCraft whose bodies are resolved, each library in order and its files in the order of their
    /// paths, with their waits and their calls; and each by its library and its name.
    fn written(&self, all: &[Vec<Resolved>]) -> (Vec<Written<'a>>, HashMap<(usize, Name), usize>) {
        let loaded = self.loaded;
        let mut functions = Vec::new();
        let mut calls_by_function: Vec<Vec<(usize, Name, &'a Statement, Id)>> = Vec::new();
        for (library, source) in loaded.iter().enumerate() {
            let Some(resolved) = all.get(library) else { continue };
            let mut files: Vec<(&str, usize)> = source.files.iter().enumerate().map(|(position, file)| (file.shown.as_str(), position)).collect();
            files.sort_unstable();
            for (shown, position) in files {
                let (Some(file), Some(done)) = (source.files.get(position), resolved.get(position)) else { continue };
                let Some(model) = file.model.as_ref() else { continue };
                let Decl::Function(function) = &model.file.decl else { continue };
                let mut walk = Walk { resolved: done, names: self.names, waits: Vec::new(), calls: Vec::new() };
                walk.body(&function.body);
                functions.push(Written { library, name: function.name, shown, source_map: &model.source_map, waits: walk.waits, calls: Vec::new() });
                calls_by_function.push(walk.calls);
            }
        }
        let mut index: HashMap<(usize, Name), usize> = HashMap::new();
        for (position, function) in functions.iter().enumerate() {
            // Of two functions of one name, which have their `LC2013`, a call reaches the first in the order of the paths.
            index.entry((function.library, function.name)).or_insert(position);
        }
        for (function, calls) in functions.iter_mut().zip(calls_by_function) {
            function.calls = calls
                .into_iter()
                .filter_map(|(library, name, statement, id)| index.get(&(library, name)).map(|callee| (*callee, statement, id)))
                .collect();
        }
        (functions, index)
    }
}

/// What stands for the functions of a chain that a message leaves out.
const GAP: &str = "…";

/// The chain of a message within `width` characters: while it is wider, the function before the last one gives way to `GAP`,
/// so that it keeps its first functions as long as it can, and always the function that waits and its primitive.
fn fit(mut texts: Vec<String>, width: usize) -> String {
    let wide = |texts: &[String]| texts.iter().map(|text| text.chars().count().saturating_add(3)).sum::<usize>() > width.saturating_add(3);
    while wide(&texts) && texts.len() > 2 {
        let cut = texts.len() - 3;
        if texts.get(cut).is_some_and(|text| text == GAP) {
            if cut == 0 {
                break;
            }
            texts.remove(cut - 1);
        } else if cut > 0 && texts.get(cut - 1).is_some_and(|text| text == GAP) {
            texts.remove(cut);
        } else if let Some(text) = texts.get_mut(cut) {
            *text = GAP.to_owned();
        }
    }
    texts.join(" → ")
}

/// What a wait or a call of an `atomic` function reaches: a wait of its own body, or a function that can wait.
#[derive(Clone, Copy)]
enum Reaches {
    Wait(Waiting),
    Through(usize),
}

/// What waits for another loop: a waiting primitive, or an `events` (spec 6.5).
#[derive(Clone, Copy)]
enum Waiting {
    Primitive(&'static Primitive),
    Events,
}

impl Waiting {
    /// As a message names it.
    fn text(self) -> String {
        match self {
            Waiting::Primitive(primitive) => format!("`{}.{}`", primitive.library.as_str(), primitive.name),
            Waiting::Events => "an `events`".to_owned(),
        }
    }
}

/// The way of each function that can wait to a wait, none for one that cannot: one walk back over the calls, breadth first
/// from the functions whose bodies wait, so each function keeps a shortest way and the walk ends on a cycle of calls.
fn toward(functions: &[Written<'_>]) -> Vec<Option<Toward>> {
    let mut callers: Vec<Vec<(usize, Id)>> = vec![Vec::new(); functions.len()];
    for (caller, function) in functions.iter().enumerate() {
        for &(callee, _, id) in &function.calls {
            if let Some(list) = callers.get_mut(callee) {
                list.push((caller, id));
            }
        }
    }
    let mut toward: Vec<Option<Toward>> = functions
        .iter()
        .enumerate()
        .map(|(position, function)| (!function.waits.is_empty()).then_some(Toward { next: None, depth: 0, end: position, before_end: None }))
        .collect();
    let mut work: VecDeque<usize> = toward.iter().enumerate().filter(|(_, way)| way.is_some()).map(|(position, _)| position).collect();
    while let Some(next) = work.pop_front() {
        let Some(Some(way)) = toward.get(next).copied() else { continue };
        for &(caller, id) in callers.get(next).map(Vec::as_slice).unwrap_or_default() {
            if let Some(slot) = toward.get_mut(caller)
                && slot.is_none()
            {
                let before_end = way.before_end.or(Some(caller));
                *slot = Some(Toward { next: Some((next, id)), depth: way.depth.saturating_add(1), end: way.end, before_end });
                work.push_back(caller);
            }
        }
    }
    toward
}

/// The walk of a body: its waits and its calls of functions written in LabCraft, in the order of the text.
struct Walk<'a, 'r> {
    resolved: &'r Resolved,
    names: &'a labcraft_types::Interner,
    waits: Vec<(&'a Statement, Id, Waiting)>,
    calls: Vec<(usize, Name, &'a Statement, Id)>,
}

impl<'a> Walk<'a, '_> {
    fn body(&mut self, body: &'a Body) {
        for statement in &body.statements {
            match &statement.kind {
                StatementKind::Binding { value, .. } => self.rhs(statement, value),
                StatementKind::Call(call) => self.call(statement, call),
                StatementKind::Gather(..) | StatementKind::Until(_) => {}
            }
        }
    }

    fn rhs(&mut self, statement: &'a Statement, value: &'a Rhs) {
        match value {
            Rhs::Call(call) => self.call(statement, call),
            Rhs::Events(events) => {
                self.waits.push((statement, events.id, Waiting::Events));
                for arm in &events.arms {
                    self.body(&arm.body);
                }
            }
            Rhs::Match(branching) | Rhs::Handle(branching) => {
                for arm in &branching.arms {
                    self.body(&arm.body);
                }
            }
            Rhs::For(structure) => self.body(&structure.body),
            Rhs::Loop(structure) => self.body(&structure.body),
            Rhs::Operand(_) | Rhs::Struct(_) => {}
        }
    }

    fn call(&mut self, statement: &'a Statement, call: &'a Call) {
        let Some(bound) = self.resolved.call(call.id) else { return };
        match bound.callee {
            Meaning::Primitive { library, name } => {
                if let Some(found) = primitive(library, self.names.resolve(name)).filter(|found| found.waits()) {
                    self.waits.push((statement, call.id, Waiting::Primitive(found)));
                }
            }
            Meaning::Function { library, name } => {
                if let Ok(library) = usize::try_from(library) {
                    self.calls.push((library, name, statement, call.id));
                }
            }
            _ => {}
        }
    }
}
