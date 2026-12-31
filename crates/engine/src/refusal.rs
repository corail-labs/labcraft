//! Why `run.start` would refuse each function for an error of the check (`docs/commands.md`, 7), said before a run is asked:
//! the window greys `Run` with it and leads to the node (ide.md 3). `check` judges, by the rule that `run.start` follows.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use labcraft_check::{CheckedFile, Meaning, Refusal as Why, stem};
use labcraft_graph::{Decl, Path, Signature, TypeExpr};
use labcraft_types::{Code, Diagnostic, Node, Severity, cut_text};

use crate::drawings::Loaded;

/// The error that refuses the runs of a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// None when the file at fault is not known: what the run reaches names something of a file that did not read.
    pub error: Option<Diagnostic>,
    /// Its message with the node: "the required input `b` of `core.add` is not wired".
    pub said: String,
}

/// `message` with the node that it names: by the function called, `of`, for an input that is not wired, else by the name of the
/// node, or its text when it has none.
pub fn with_its_node(message: &str, node: Option<&Node>, of: Option<&str>) -> String {
    if let (Some(input), Some(of)) = (message.strip_suffix(" is not wired").filter(|input| input.starts_with("the required input `")), of) {
        return format!("{input} of `{of}` is not wired");
    }
    match node {
        Some(Node { name: Some(name), .. }) => format!("{message}, in the node `{name}`"),
        Some(Node { name: None, text }) => format!("{message}, in `{}`", cut_text(text)),
        None => message.to_owned(),
    }
}

/// The refusals of the functions of a folder, by their file.
pub(crate) struct Refusals<'a> {
    loaded: &'a Loaded,
    /// The files checked, by their name in reports.
    files: &'a HashMap<&'a str, usize>,
    why: Vec<Option<Why>>,
    /// The files with errors, by their library and the name that they declare, which is that of the file.
    faulty: HashMap<(String, String), &'a str>,
    /// The files of the types checked, by their library and their name.
    types: HashMap<(String, String), usize>,
    leant: HashMap<usize, Option<&'a str>>,
    /// What is left of [`BUDGET`].
    budget: usize,
    /// By the file of the error, and whether it is that of the function: one for all the functions that it refuses.
    made: HashMap<(String, bool), Option<Arc<Refusal>>>,
}

impl<'a> Refusals<'a> {
    pub fn of(loaded: &'a Loaded, files: &'a HashMap<&'a str, usize>) -> Refusals<'a> {
        // With no error, nothing is refused: most checks of a project that runs stop here.
        let checked = loaded.checked.as_ref().filter(|_| loaded.report.errors() > 0);
        let why = checked.map(labcraft_check::Checked::refusals).unwrap_or_default();
        let shown = loaded.functions.iter().map(|function| function.shown.as_str()).chain(loaded.type_files.iter().map(String::as_str));
        let faulty = shown
            .filter(|file| loaded.report.counts_of(file).errors > 0)
            .map(|file| ((library_of(loaded, file), stem(file).into_owned()), file))
            .collect();
        let of_types = files.iter().filter(|(file, _)| checked.is_some() && file.ends_with(".lct"));
        let types = of_types.map(|(file, at)| ((library_of(loaded, file), stem(file).into_owned()), *at)).collect();
        Refusals { loaded, files, why, faulty, types, leant: HashMap::new(), budget: BUDGET, made: HashMap::new() }
    }

    /// Why a run of the function of `file` is refused; none when it is not.
    pub fn of_file(&mut self, file: &str) -> Option<Arc<Refusal>> {
        // A file that did not read is not among those checked: its own errors refuse it, whatever the list of the report keeps.
        if self.loaded.report.counts_of(file).errors > 0 {
            return self.made(file, true).or_else(|| Some(Arc::new(unknown())));
        }
        let found = match self.why.get(*self.files.get(file)?).copied().flatten()? {
            Why::Error(at) => self.shown(at).and_then(|at| self.made(at, false).or_else(|| self.of_manifest(at))),
            Why::Elsewhere(at) => self.leant_on(at).and_then(|at| self.made(at, false)),
        };
        Some(found.unwrap_or_else(|| Arc::new(unknown())))
    }

    fn shown(&self, file: usize) -> Option<&'a str> {
        self.loaded.checked.as_ref()?.files.get(file).map(|file| file.shown.as_str())
    }

    /// The error of the manifest of the library of this file, in its folder or one above.
    fn of_manifest(&mut self, file: &str) -> Option<Arc<Refusal>> {
        let folders =
            std::iter::successors(file.rsplit_once('/').map(|(folder, _)| folder), |folder| folder.rsplit_once('/').map(|(above, _)| above));
        let manifests: Vec<String> = folders.map(|folder| format!("{folder}/labcraft.toml")).chain(["labcraft.toml".to_owned()]).collect();
        manifests.iter().find_map(|manifest| self.made(manifest, false))
    }

    /// The file with an error that this one leans on: by the path that its body writes, by the types of its signature, or by those of
    /// what it calls, the nearest first.
    fn leant_on(&mut self, at: usize) -> Option<&'a str> {
        if let Some(found) = self.leant.get(&at) {
            return *found;
        }
        let mut functions = vec![at];
        let mut seen = HashSet::from([at]);
        let mut next = 0;
        let mut found = None;
        while let Some(at) = functions.get(next).copied().filter(|_| found.is_none() && self.budget > 0) {
            next += 1;
            let Some(file) = self.file(at) else { continue };
            found = file.resolved.leans_on().and_then(|path| self.named(&file.shown, path)).or_else(|| self.through_types(at));
            self.budget = self.budget.saturating_sub(1 + file.resolved.calls().len());
            functions.extend(self.called_by(file).filter(|callee| seen.insert(*callee)));
        }
        self.leant.insert(at, found);
        found
    }

    /// The functions that a file calls.
    fn called_by(&self, file: &'a CheckedFile) -> impl Iterator<Item = usize> + use<'a> {
        let libraries = self.loaded.checked.as_ref().map(|checked| checked.libraries.as_slice()).unwrap_or_default();
        file.resolved.calls().iter().filter_map(|call| match call.callee {
            Meaning::Function { library, name } => libraries.get(library as usize)?.functions.get(&name)?.file.map(|file| file as usize),
            _ => None,
        })
    }

    fn file(&self, at: usize) -> Option<&'a CheckedFile> {
        self.loaded.checked.as_ref()?.files.get(at)
    }

    /// The file with an error that `path`, written in `file`, names.
    fn named(&self, file: &str, path: &str) -> Option<&'a str> {
        named(self.loaded, file, path).into_iter().find_map(|named| self.faulty.get(&named).copied())
    }

    /// The first type with an error among those of the signature of a function, and those that they are made of.
    fn through_types(&mut self, function: usize) -> Option<&'a str> {
        let mut files = vec![function];
        let mut seen = HashSet::from([function]);
        let mut next = 0;
        while let Some(at) = files.get(next).copied() {
            next += 1;
            let Some(file) = self.file(at) else { continue };
            for path in types_of(&file.file.decl, self.budget) {
                self.budget = self.budget.saturating_sub(1);
                let path: Vec<&str> = path.segments().map(|segment| self.loaded.names.resolve(segment)).collect();
                let path = path.join(".");
                if let Some(found) = self.named(&file.shown, &path) {
                    return Some(found);
                }
                let declared = named(self.loaded, &file.shown, &path).into_iter();
                let known = declared.filter_map(|named| self.types.get(&named).copied());
                files.extend(known.filter(|at| seen.insert(*at)));
            }
        }
        None
    }

    /// The refusal by the first error of `file`, `own` when it is that of the function.
    fn made(&mut self, file: &str, own: bool) -> Option<Arc<Refusal>> {
        if let Some(made) = self.made.get(&(file.to_owned(), own)) {
            return made.clone();
        }
        let first = self.loaded.report.first_of(file).into_iter().find(|diagnostic| diagnostic.severity() == Severity::Error);
        let made = first.map(|error| {
            let mut said = with_its_node(&error.message, error.node.as_ref(), self.called(&error).as_deref());
            if !own {
                let known = self.files.contains_key(file) && file.ends_with(".lcf");
                let name = if known { stem(file) } else { file.into() };
                said.push_str(&format!(", in `{name}`"));
            }
            Arc::new(Refusal { error: Some(error), said })
        });
        self.made.insert((file.to_owned(), own), made.clone());
        made
    }

    /// What the call that `error` is on calls, for an input that is not wired.
    fn called(&self, error: &Diagnostic) -> Option<String> {
        let file = *self.files.get(error.file.as_str()).filter(|_| error.code() == Code::Lc2101)?;
        self.loaded.checked.as_ref()?.called_at(file, error.span?, &self.loaded.names)
    }
}

/// The calls and the types looked through at a check, for all the functions together, to find the files at fault: past it, a
/// function says that something it uses has an error.
const BUDGET: usize = 100_000;

/// What `path`, written in `file`, can name, each by its library and its name: `driver.measure` or `driver.Mode.Fast` of another
/// library, the longest first, then `measure` or `Mode.Fast` of its own.
fn named(loaded: &Loaded, file: &str, path: &str) -> Vec<(String, String)> {
    let segments: Vec<&str> = path.split('.').collect();
    let elsewhere = (1..segments.len()).rev().filter_map(|at| Some((segments.get(..at)?.join("."), (*segments.get(at)?).to_owned())));
    let own = segments.first().map(|first| (library_of(loaded, file), (*first).to_owned()));
    elsewhere.chain(own).collect()
}

fn of_signature(signature: &Signature) -> Vec<&TypeExpr> {
    signature.params.iter().map(|param| &param.ty).chain(signature.outputs.iter().map(|output| &output.ty)).collect()
}

/// The paths of the types that a signature, or the definition of a type, writes: `most` of them.
fn types_of(decl: &Decl, most: usize) -> Vec<&Path> {
    let mut pending: Vec<&TypeExpr> = match decl {
        Decl::Function(function) => of_signature(&function.signature),
        Decl::Extern(function) => of_signature(&function.signature),
        Decl::Type(declared) => vec![&declared.ty],
    };
    pending.reverse();
    let mut found = Vec::new();
    while let Some(ty) = pending.pop().filter(|_| found.len() < most) {
        match ty {
            TypeExpr::Named(named) => {
                found.push(&named.path);
                pending.extend(&named.args);
            }
            TypeExpr::Array(array) => pending.push(&array.element),
            TypeExpr::Struct(fields) => pending.extend(fields.fields.iter().rev().map(|field| &field.ty)),
            TypeExpr::Enum(variants) => pending.extend(variants.variants.iter().flat_map(|variant| &variant.payload)),
            TypeExpr::Fn(function) => pending.extend(function.params.iter().map(|param| &param.ty).chain(&function.outputs)),
        }
    }
    found
}

/// The library of a file by its folder under the one open, as the files name it: `drivers.dmm` for `drivers/dmm/read.lcf`, or
/// `bench.drivers.dmm` when the manifest of the folder open names it `bench` (spec 4.2).
fn library_of(loaded: &Loaded, file: &str) -> String {
    let root = loaded.root.as_deref().unwrap_or_default();
    let under = file.strip_prefix(root).and_then(|under| under.strip_prefix('/')).unwrap_or(file);
    let Some((folder, _)) = under.rsplit_once('/') else { return String::new() };
    let folder = folder.replace('/', ".");
    let own_name = loaded.checked.as_ref().and_then(|checked| checked.libraries.iter().find_map(|library| library.own_name.as_deref()));
    own_name.map_or_else(|| folder.clone(), |own_name| format!("{own_name}.{folder}"))
}

fn unknown() -> Refusal {
    Refusal { error: None, said: "something that it uses has an error, which `Problems` lists".to_owned() }
}
