//! What each name of a function or of a type that a file writes means, with the library that it goes through: what a move of a
//! declaration to another library rewrites (commands.md 9.12, `library.move`), and compares after it.

use std::collections::{HashMap, HashSet};

use labcraft_graph::{Decl, Id, Operand, PathAt};
use labcraft_types::{Interner, Name};

use crate::declare::is_language_type;
use crate::{Checked, CheckedFile, DeclaredLibrary, Meaning};

/// The most segments of a path that can name a library: a path of a project has no more folders (commands.md 2), and a path of a file may
/// have as many as its bytes allow.
const MAX_SEGMENTS: usize = 64;

/// A name of a function or of a type, where a file writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Written {
    /// The path, or the bracket of an array of one function (`[f]`, R-5).
    pub id: Id,
    /// The library that it names, by its index in [`Checked::libraries`].
    pub library: u32,
    /// How many segments of the path name that library: none in a file of its own.
    pub prefix: usize,
    /// These segments, separated by `.`.
    pub through: String,
    pub name: Name,
    /// The library declares it, or has a file that does not read and may.
    pub declared: bool,
}

/// The library that a path goes through, how many of its segments name it, and whether it declares what they lead to.
type Through = (u32, usize, bool);

impl Checked {
    /// The names of functions and types that each file of [`Checked::files`] writes, in its order: calls, references, types, constructions
    /// and variants, those of the primitives left out.
    pub fn written(&self, names: &Interner) -> Vec<Vec<Written>> {
        // What a file that lacks the `use` of a library names, looked up once for all the files.
        let known = self.libraries.iter().flat_map(|library| [library.called.as_str(), library.name.as_str()]);
        let known: HashMap<&str, u32> = known.filter_map(|name| Some((name, self.library_called(name)?.0))).collect();
        self.files.iter().map(|file| self.written_in(names, &known, file)).collect()
    }

    fn written_in(&self, names: &Interner, known: &HashMap<&str, u32>, found: &CheckedFile) -> Vec<Written> {
        let Some(own) = self.libraries.get(found.library as usize) else { return Vec::new() };
        let text_of = |segments: &[Name]| segments.iter().map(|segment| names.resolve(*segment)).collect::<Vec<_>>().join(".");
        let uses: HashSet<String> = found.file.uses.iter().map(|line| text_of(&line.path.segments().collect::<Vec<_>>())).collect();
        let generics: Vec<Name> = match &found.file.decl {
            Decl::Function(function) => function.signature.generics.iter().map(|generic| generic.name).collect(),
            Decl::Extern(function) => function.signature.generics.iter().map(|generic| generic.name).collect(),
            Decl::Type(declared) => declared.generics.iter().map(|generic| generic.name).collect(),
        };
        // Whether the library declares what the segments after `count` name where the path stands: a function `f64` is not the type.
        let declares = |library: &DeclaredLibrary, at: PathAt, segments: &[Name], count: usize| {
            let Some(name) = segments.get(count) else { return false };
            let (last, variant) = (segments.len() == count + 1, segments.len() == count + 2);
            let (function, ty) = match at {
                PathAt::Callee => (last, last || variant),
                PathAt::Operand => (last, variant),
                PathAt::Variant => (false, variant),
                _ => (false, last),
            };
            (function && library.functions.contains_key(name))
                || (ty && library.types.contains_key(name))
                || ((function || ty) && library.broken_names.may_declare(names.resolve(*name)))
        };
        // The library that a path starts with, how many segments name it, and whether it declares the one after them.
        let through = |at: PathAt, segments: &[Name]| -> Option<Through> {
            let longest = || (1..segments.len().min(MAX_SEGMENTS + 1)).rev();
            let mut undeclared = None;
            for count in longest() {
                let called = text_of(segments.get(..count)?);
                if !uses.contains(&called) {
                    continue;
                }
                // A primitive, or a library that is not there.
                let library = *own.imports.get(&called)?;
                let declared = self.libraries.get(library as usize).is_some_and(|found| declares(found, at, segments, count));
                if declared {
                    return Some((library, count, true));
                }
                undeclared = undeclared.or(Some((library, count, false)));
            }
            if declares(own, at, segments, 0) {
                return Some((found.library, 0, true));
            }
            // A library that the file lacks the `use` of (`LC2005`).
            let unimported = longest().find_map(|count| {
                let called = text_of(segments.get(..count)?);
                let library = *own.imports.get(&called).or_else(|| known.get(called.as_str()))?;
                let declared = declares(self.libraries.get(library as usize)?, at, segments, count);
                declared.then_some((library, count, true))
            });
            unimported.or(undeclared)
        };
        // A path is often written many times, and each costs a search.
        let mut places: HashMap<(PathAt, Vec<Name>), Option<Through>> = HashMap::new();
        let mut said = Vec::new();
        let mut arrays = Vec::new();
        let default = names.find("default");
        found.file.clone().names_mut(
            default,
            &mut |at, path| {
                if matches!(at, PathAt::Use | PathAt::Category | PathAt::Source) {
                    return;
                }
                let segments: Vec<Name> = path.segments().collect();
                // A generic variable, or a type of the language, which no library declares (spec 4).
                let bare = at == PathAt::Type && segments.len() == 1;
                if bare && (generics.contains(&path.first) || is_language_type(names.resolve(path.first))) {
                    return;
                }
                let place = match found.resolved.of(path.id) {
                    Meaning::Function { library, .. } => Some((library, segments.len() - 1, true)),
                    Meaning::None | Meaning::Variant { .. } | Meaning::Type(_) => {
                        *places.entry((at, segments.clone())).or_insert_with(|| through(at, &segments))
                    }
                    _ => None,
                };
                if let Some((library, prefix, declared)) = place
                    && let Some(name) = segments.get(prefix).copied()
                {
                    let through = text_of(segments.get(..prefix).unwrap_or_default());
                    said.push(Written { id: path.id, library, prefix, through, name, declared });
                }
            },
            &mut |operand| {
                if let Operand::Bracket(id, _) = operand
                    && let Meaning::ArrayOfFunction { library, name } = found.resolved.of(*id)
                {
                    arrays.push(Written { id: *id, library, prefix: 0, through: String::new(), name, declared: true });
                }
            },
        );
        said.extend(arrays);
        said
    }
}
