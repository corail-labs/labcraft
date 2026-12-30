//! What a run of one function reaches (`docs/cli.md`, 6.1): the functions it calls and names as references, and the
//! types they use, in every library. A run is refused for an error there, and for what lowering could not read.

use std::collections::{HashMap, HashSet};

use labcraft_graph::Decl;
use labcraft_types::{Interner, LibraryId, Name, Span, Ty, TyId, normalize};

use crate::{Checked, CheckedFile, Meaning};

/// What a run of one function reaches, by index in `Checked::files`, each file once, in the order it is found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    /// The function run first, then what it calls and names, through every library.
    pub functions: Vec<u32>,
    /// The `.lct` files of the types they use, and of the types those types use.
    pub types: Vec<u32>,
    /// What a run could not lower, though the file says nothing of it: the cause is in another file, which has its
    /// diagnostic (a file that did not read, a type with an error).
    pub unresolved: Vec<Unresolved>,
}

/// Why a reached function cannot be lowered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unresolved {
    /// A call of this file binds to nothing.
    Call { file: u32 },
    /// A value of this file, or its signature, has a type that an error left unknown.
    Type { file: u32 },
    /// A name of this file stays unknown because of a mistake in another file: a file that did not read may declare it, or
    /// its declaration has an error ([`crate::Resolved::leans_elsewhere`]).
    Elsewhere { file: u32 },
}

/// Why a run of a function would be refused ([`Checked::refusals`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// An error in this file of `Checked::files`, the nearest to the function by its calls and its types, or in the
    /// manifest of the library of that file.
    Error(usize),
    /// This file, which it reaches, leans on a file that did not read, or whose declaration has an error.
    Elsewhere(usize),
}

/// What a file reaches by itself.
#[derive(Default)]
struct Direct {
    functions: Vec<u32>,
    types: Vec<TyId>,
    unresolved_call: bool,
    unresolved_type: bool,
}

impl Reach {
    /// Whether `docs/cli.md`, 6.1, refuses the run: an error in what it reaches, its types included, or what could not be
    /// lowered; under `--deny-warnings`, also a warning in a reached file of the folder given. A warning in a dependency
    /// never refuses a run, since the user cannot fix it there. A file of the folder that the run reaches through a
    /// `--lib-path` copy of it, as a dependency, is a file of the folder: its warnings are those that the folder found in it.
    pub fn refuses(&self, checked: &Checked, deny_warnings: bool) -> bool {
        if !self.unresolved.is_empty() {
            return true;
        }
        let checked_library = |file: &CheckedFile| checked.libraries.get(file.library as usize).is_some_and(|library| library.checked);
        // The files of the folder by how they are shown, which a copy shares.
        let of_the_folder: std::collections::HashMap<&str, usize> = if deny_warnings {
            checked.files.iter().enumerate().filter(|(_, file)| checked_library(file)).map(|(index, file)| (file.shown.as_str(), index)).collect()
        } else {
            std::collections::HashMap::new()
        };
        self.functions.iter().chain(&self.types).any(|file| {
            let counts = checked.counts_of(*file as usize);
            // What the manifest of its library says wrong of `atomic` too: the run would go on without it (cli.md 3).
            let library = checked.files.get(*file as usize).and_then(|file| checked.libraries.get(file.library as usize));
            if counts.errors > 0 || library.is_some_and(|library| library.atomic_refused) {
                return true;
            }
            let Some(reached) = checked.files.get(*file as usize).filter(|_| deny_warnings) else { return false };
            if checked_library(reached) {
                return counts.warnings > 0;
            }
            of_the_folder.get(reached.shown.as_str()).is_some_and(|index| checked.counts_of(*index).warnings > 0)
        })
    }
}

impl Checked {
    /// The file of the function that a run names from the root of the project (`docs/cli.md`, 6): `check_voltage`,
    /// `dmm_driver.measure`, or `meas.dmm_driver.measure` as a file of a folder whose manifest names it `meas` does (spec 4.2).
    /// Only a function of the folder given or of one of its sub-libraries.
    pub fn function_named(&self, path: &str, names: &Interner) -> Option<usize> {
        let segments: Vec<std::borrow::Cow<'_, str>> = path.split('.').map(normalize).collect();
        if segments.iter().any(|segment| segment.is_empty()) {
            return None;
        }
        let (function, library) = segments.split_last()?;
        let library = library.join(".");
        let function = names.find(function)?;
        let project = || self.libraries.iter().filter(|declared| declared.checked);
        let library = project().find(|declared| declared.name == library).or_else(|| project().find(|declared| declared.called == library))?;
        library.functions.get(&function)?.file.map(|file| file as usize)
    }

    /// What a run of the function in this file of `files` reaches. Only for a [`crate::check_for_run`] (`for_run`): otherwise
    /// the files of the dependencies are not there, and nothing of theirs is reached.
    pub fn reach(&self, function: usize) -> Reach {
        let mut reach = Reach::default();
        let libraries: HashMap<LibraryId, usize> = self.libraries.iter().enumerate().map(|(index, library)| (library.id, index)).collect();
        let mut seen_files: HashSet<u32> = HashSet::new();
        let mut seen_types: HashSet<TyId> = HashSet::new();
        let mut pending_functions: Vec<u32> = Vec::new();
        let mut pending_types: Vec<TyId> = Vec::new();
        if let Ok(first) = u32::try_from(function)
            && self.files.get(function).is_some()
        {
            seen_files.insert(first);
            pending_functions.push(first);
        }
        // Calls and references, file by file: a work list, since a chain of calls can be as long as a library.
        let mut next = 0;
        while let Some(&file) = pending_functions.get(next) {
            next += 1;
            reach.functions.push(file);
            let Some(checked) = self.files.get(file as usize) else { continue };
            let direct = self.direct(checked);
            pending_functions.extend(direct.functions.iter().filter(|callee| seen_files.insert(**callee)));
            pending_types.extend(direct.types.iter().filter(|ty| seen_types.insert(**ty)));
            if direct.unresolved_call {
                reach.unresolved.push(Unresolved::Call { file });
            }
            if direct.unresolved_type {
                reach.unresolved.push(Unresolved::Type { file });
            }
            if checked.resolved.leans_elsewhere() {
                reach.unresolved.push(Unresolved::Elsewhere { file });
            }
        }
        // The types, down to the `.lct` files that declare them.
        while let Some(ty) = pending_types.pop() {
            let (file, mut children) = self.parts(ty, &libraries);
            if let Some(file) = file.filter(|file| seen_files.insert(*file)) {
                reach.types.push(file);
            }
            children.retain(|child| seen_types.insert(*child));
            pending_types.append(&mut children);
        }
        reach
    }

    /// What this file calls and names itself, and the types it uses, each once.
    fn direct(&self, checked: &CheckedFile) -> Direct {
        let mut direct = Direct::default();
        let mut seen_functions: HashSet<u32> = HashSet::new();
        let mut seen_types: HashSet<TyId> = HashSet::new();
        let function_of = |library: u32, name: Name| self.libraries.get(library as usize)?.functions.get(&name)?.file;
        for meaning in checked.resolved.meanings() {
            let callee = match *meaning {
                Meaning::Function { library, name } | Meaning::ArrayOfFunction { library, name } => function_of(library, name),
                Meaning::Call(index) => match checked.resolved.calls().get(index as usize).map(|call| call.callee) {
                    Some(Meaning::Function { library, name }) => function_of(library, name),
                    Some(Meaning::None) | None => {
                        direct.unresolved_call = true;
                        None
                    }
                    // A primitive, or a variant built by a call.
                    Some(_) => None,
                },
                Meaning::Value(id) => {
                    direct.unresolved_type |= checked.resolved.ty(id) == TyId::ERROR;
                    None
                }
                _ => None,
            };
            direct.functions.extend(callee.filter(|callee| seen_functions.insert(*callee)));
        }
        // The types of its signature, read even when nothing reads an input.
        let signature = match &checked.file.decl {
            Decl::Function(function) => Some(function.name),
            Decl::Extern(function) => Some(function.name),
            Decl::Type(_) => None,
        };
        let declared = signature.and_then(|name| self.libraries.get(checked.library as usize)?.functions.get(&name));
        let of_signature = declared
            .into_iter()
            .flat_map(|declared| declared.params.iter().map(|param| param.ty).chain(declared.outputs.iter().map(|output| output.ty)));
        // A type that holds the error type, `[Place]` with a `Place` that has an error, is no value a run can make, whatever
        // passes 3 and 4 marked: a net under every place where they stay silent. The error type alone is also what an id
        // with no type gets, so only a value says it is unknown (above).
        let of_ids = checked.resolved.types().iter().copied().filter(|ty| *ty != TyId::ERROR);
        for ty in of_signature.chain(of_ids) {
            if seen_types.insert(ty) {
                direct.unresolved_type |= self.types.has_error(ty);
                direct.types.push(ty);
            }
        }
        direct
    }

    /// The `.lct` file that declares this type, when there is one, and the types it is made of. `libraries`, their indexes.
    fn parts(&self, ty: TyId, libraries: &HashMap<LibraryId, usize>) -> (Option<u32>, Vec<TyId>) {
        let mut file = None;
        let children = match self.types.get(ty) {
            Ty::Array { element: child, .. } | Ty::Waveform(child) | Ty::Queue(child) | Ty::Notifier(child) | Ty::Ref(child) => vec![*child],
            Ty::Struct(fields) => fields.iter().map(|(_, ty)| *ty).collect(),
            Ty::Enum(variants) => variants.iter().flat_map(|variant| variant.values.iter().copied()).collect(),
            Ty::Function { params, outputs } => params.iter().map(|param| param.ty).chain(outputs.iter().copied()).collect(),
            Ty::Named { library, name } => {
                let declared = libraries.get(library).and_then(|index| self.libraries.get(*index));
                file = declared.and_then(|declared| declared.type_files.get(name)).copied();
                declared.and_then(|declared| declared.types.get(name)).map(|declared| declared.definition).into_iter().collect()
            }
            Ty::Error | Ty::Bool | Ty::Number { .. } | Ty::String | Ty::Bytes | Ty::Timestamp | Ty::Duration | Ty::ErrorValue | Ty::Variable(_) => {
                Vec::new()
            }
        };
        (file, children)
    }

    /// For each file of `files`, why a run that starts at its function is refused, as [`Reach::refuses`] judges it without
    /// `--deny-warnings`; none for one that is not, and for a type. In one walk back from the files at fault, so that a
    /// host asks it for every function at each check, whatever they call. After a plain [`crate::check`], the bodies of
    /// the dependencies are not there: an error in one of them refuses nothing here.
    pub fn refusals(&self) -> Vec<Option<Refusal>> {
        let libraries: HashMap<LibraryId, usize> = self.libraries.iter().enumerate().map(|(index, library)| (library.id, index)).collect();
        // The places of the walk: the files, then the types, as they are found.
        let mut at_type: HashMap<TyId, usize> = HashMap::new();
        let mut types: Vec<TyId> = Vec::new();
        let mut used_by: Vec<Vec<usize>> = vec![Vec::new(); self.files.len()];
        let mut errors: Vec<usize> = Vec::new();
        let mut unresolved: Vec<usize> = Vec::new();
        let mut cause: Vec<Option<Refusal>> = vec![None; self.files.len()];
        let faulty = |file: usize| {
            let library = self.files.get(file).and_then(|file| self.libraries.get(file.library as usize));
            self.counts_of(file).errors > 0 || library.is_some_and(|library| library.atomic_refused)
        };
        let found = |ty: TyId, by: usize, used_by: &mut Vec<Vec<usize>>, types: &mut Vec<TyId>, at_type: &mut HashMap<TyId, usize>| {
            let at = *at_type.entry(ty).or_insert_with(|| {
                types.push(ty);
                used_by.push(Vec::new());
                used_by.len() - 1
            });
            if let Some(users) = used_by.get_mut(at) {
                users.push(by);
            }
        };
        for (index, file) in self.files.iter().enumerate() {
            if matches!(file.file.decl, Decl::Type(_)) {
                continue;
            }
            let direct = self.direct(file);
            for callee in &direct.functions {
                if let Some(users) = used_by.get_mut(*callee as usize) {
                    users.push(index);
                }
            }
            for ty in &direct.types {
                found(*ty, index, &mut used_by, &mut types, &mut at_type);
            }
            if faulty(index) {
                errors.push(index);
                if let Some(cause) = cause.get_mut(index) {
                    *cause = Some(Refusal::Error(index));
                }
            } else if direct.unresolved_call || direct.unresolved_type || file.resolved.leans_elsewhere() {
                unresolved.push(index);
            }
        }
        let mut next = 0;
        while let Some(&ty) = types.get(next) {
            let at = self.files.len() + next;
            next += 1;
            let (file, children) = self.parts(ty, &libraries);
            for child in children {
                found(child, at, &mut used_by, &mut types, &mut at_type);
            }
            cause.resize(cause.len().max(at + 1), None);
            if let Some(file) = file.map(|file| file as usize).filter(|file| faulty(*file)) {
                errors.push(at);
                if let Some(cause) = cause.get_mut(at) {
                    *cause = Some(Refusal::Error(file));
                }
            }
        }
        // From the nearest: an error first, then what was left unknown by a mistake that another file has.
        for (start, unknown) in [(errors, false), (unresolved, true)] {
            let mut reached = start;
            if unknown {
                reached.retain(|place| cause.get(*place).is_some_and(Option::is_none));
                for place in &reached {
                    if let Some(cause) = cause.get_mut(*place) {
                        *cause = Some(Refusal::Elsewhere(*place));
                    }
                }
            }
            let mut next = 0;
            while let Some(&place) = reached.get(next) {
                next += 1;
                let why = cause.get(place).copied().flatten();
                for &user in used_by.get(place).into_iter().flatten() {
                    if let Some(of_user) = cause.get_mut(user).filter(|of_user| of_user.is_none()) {
                        *of_user = why;
                        reached.push(user);
                    }
                }
            }
        }
        cause.truncate(self.files.len());
        cause
    }

    /// The function called at this place of a file, as a file of another library names it (`core.add`), or by its name alone for
    /// one of the root.
    pub fn called_at(&self, file: usize, span: Span, names: &Interner) -> Option<String> {
        let file = self.files.get(file)?;
        let mut spans = file.source_map.spans().iter().zip(file.resolved.meanings());
        let call = spans.find_map(|(at, meaning)| match meaning {
            Meaning::Call(call) if *at == span => Some(*call),
            _ => None,
        })?;
        match file.resolved.calls().get(call as usize)?.callee {
            Meaning::Primitive { library, name } => Some(format!("{}.{}", library.as_str(), names.resolve(name))),
            Meaning::Function { library, name } => {
                let library = self.libraries.get(library as usize)?.name.as_str();
                let name = names.resolve(name);
                Some(if library.is_empty() { name.to_owned() } else { format!("{library}.{name}") })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests;
