//! `library.rename` in the files of a project (commands.md 6.7): every `use` of a library, and every name written with it. What each
//! file calls the library, `engine` gives, from what `check` found; the folder and the manifest are its business too.

use std::collections::{BTreeMap, HashMap, HashSet};

use labcraft_graph::{Id, Path, PathAt};
use labcraft_types::{Limits, Name};

use crate::whole::{Parsed, generics_of, set_segment, values_of};
use crate::{EditError, Files, cut};

/// The most segments of the name of a library: a path of a project has no more folders (commands.md 2), and a path of a file may have as
/// many as its bytes allow.
const MAX_SEGMENTS: usize = 64;

/// What each `use` of the files of one library finds, by its name (`meas.raw`): the place in it, from 0, of the segment that a rename
/// changes, or `None` for a library that keeps its name.
pub type Imports = HashMap<String, Option<usize>>;

/// A library renamed, for [`rename_library`]. Its functions are given the path of a file.
pub struct LibraryRename<'a> {
    pub new: &'a str,
    /// The names, one segment each, that the library has now.
    pub old: &'a HashSet<&'a str>,
    /// `None` for a file that no library holds.
    pub imports: &'a dyn Fn(&str) -> Option<&'a Imports>,
    /// The libraries whose name changes, as a file that lacks their `use` writes them (`LC2005`), with the place of that segment.
    pub unimported: &'a HashMap<&'a str, usize>,
    /// Whether the library of the file declares a function or a type of this name.
    pub declares: &'a dyn Fn(&str, &str) -> bool,
    /// Whether `check` found that this path of the file names no library, whatever it starts with: a value, an element, a category of
    /// error.
    pub is_other: &'a dyn Fn(&str, Id) -> bool,
}

/// Refuses a name that no library can bear, `parameter` holding it.
pub fn library_name(name: &str, parameter: &'static str) -> Result<(), EditError> {
    crate::names::valid(name, parameter)
}

/// The new text of each file of `files` that names the library, by its path. A file that does not parse and writes the name stops it
/// (`file.unparsed`), and so does one that already gives the new name to something else (`name.taken`).
pub fn rename_library(files: &Files, renamed: &LibraryRename, limits: &Limits) -> Result<BTreeMap<String, String>, EditError> {
    let mut texts = BTreeMap::new();
    for (path, text) in files.iter() {
        let Some(imports) = (renamed.imports)(path) else { continue };
        if !renamed.old.iter().any(|name| crate::writes_name(text, name)) {
            continue;
        }
        let mut parsed = Parsed::read(path, text, limits)?;
        if rename_in(&mut parsed, path, imports, renamed)? {
            let now = parsed.render(limits)?;
            if now != text {
                texts.insert(path.to_owned(), now);
            }
        }
    }
    Ok(texts)
}

/// Renames the library in one file. Whether it changed anything.
fn rename_in(parsed: &mut Parsed, path: &str, imports: &Imports, renamed: &LibraryRename) -> Result<bool, EditError> {
    let new = parsed.names.intern(renamed.new);
    let values = values_of(&parsed.file);
    let generics = generics_of(&parsed.file);
    let default = parsed.names.find("default");
    let names = &parsed.names;
    let text_of = |segments: &[Name]| segments.iter().map(|segment| names.resolve(*segment)).collect::<Vec<_>>().join(".");
    // A `use` that finds nothing still hides what is shorter.
    let uses: HashSet<String> = parsed.file.uses.iter().map(|line| text_of(&line.path.segments().collect::<Vec<_>>())).collect();
    // The library that a path starts with, the longest first (R-1): how many segments name it, and the place that changes.
    let library_of = |segments: &[Name]| {
        let first = segments.first().map(|first| names.resolve(*first)).unwrap_or_default();
        (1..segments.len().min(MAX_SEGMENTS + 1)).rev().find_map(|count| {
            let called = text_of(segments.get(..count)?);
            if let Some(place) = imports.get(&called) {
                return Some((count, *place));
            }
            if uses.contains(&called) {
                return Some((count, None));
            }
            // `State.Init` is of a type `State` of the library before it is of a library that no `use` names.
            let place = renamed.unimported.get(called.as_str()).filter(|_| !(renamed.declares)(path, first))?;
            Some((count, Some(*place)))
        })
    };
    // What the libraries are named now, and the other paths that hold the new name, those of a `use` apart.
    let mut now: HashSet<Vec<Name>> = HashSet::new();
    let mut others: Vec<(Vec<Name>, bool)> = Vec::new();
    let mut first = false;
    parsed.file.paths_mut(default, &mut |at, found: &mut Path| {
        let is_use = at == PathAt::Use;
        if matches!(at, PathAt::Category | PathAt::Source) || (!is_use && (renamed.is_other)(path, found.id)) {
            return;
        }
        let segments: Vec<Name> = found.segments().collect();
        let library = if is_use { imports.get(&text_of(&segments)).map(|place| (segments.len(), *place)) } else { library_of(&segments) };
        match library {
            // It bears that name already: the file is not written for it.
            Some((_, Some(place))) if segments.get(place) == Some(&new) => {}
            Some((count, Some(place))) => {
                set_segment(found, place, new);
                now.insert(found.segments().take(count).collect());
                first |= place == 0;
            }
            _ if segments.contains(&new) => others.push((segments, is_use)),
            _ => {}
        }
    });
    if now.is_empty() {
        return Ok(false);
    }
    let read_as =
        |(other, is_use): &(Vec<Name>, bool)| now.iter().any(|library| other.starts_with(library) && (*is_use || other.len() > library.len()));
    // No value can have the first name of a library that its file imports, and no function or type of its library (R-1).
    let bears = || values.contains(&new) || generics.contains(&new) || (renamed.declares)(path, renamed.new);
    if (first && bears()) || others.iter().any(read_as) {
        let message = format!("`{}` names something else already in `{path}`, which would read it as the library", cut(renamed.new));
        return Err(EditError::new("name.taken", message).of("name"));
    }
    Ok(true)
}
