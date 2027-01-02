//! The files of a library of another folder, read only and named as reports name them, `<linked>/meas/read_volts.lcf` (commands.md 9.12):
//! where one is, and what `functions.list` gives of each library. Nothing here writes, and no other path outside the project is read.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use labcraft_check::manifest::Manifest;
use labcraft_check::{Checked, DeclaredLibrary, LINKED, LibrarySource, PrimitiveLibrary};
use labcraft_format::is_name;
use labcraft_graph::File;
use labcraft_types::{Code, Interner, Limits, normalize};

use super::is_linked_file;
use crate::error::CommandError;
use crate::folders::library_of;
use crate::functions::{Entry, entries_of, private_of};
use crate::paths::{self, Place, Wanted};
use crate::session::Session;
use crate::walk::{self, ContentStamp, Walked};

/// Whether a library of the language, which nothing replaces, has this name: an entry that bears it is never used (`LC0110`).
pub(crate) fn is_never_used(name: &str) -> bool {
    PrimitiveLibrary::from_name(name).is_some_and(|library| !library.gives_way())
}

/// The libraries of `dependencies` that a check read, each once, without their sub-libraries nor those that no `use` reads.
pub(crate) fn linked_in(checked: &Checked) -> impl Iterator<Item = &DeclaredLibrary> {
    let top = checked.libraries.iter().filter(|library| library.linked.is_some() && !library.called.contains('.'));
    top.filter(|library| !is_never_used(&library.called))
}

/// Where the library `name` of `dependencies` is, as a check found it.
pub(crate) fn place_in<'c>(checked: &'c Checked, name: &str) -> Option<&'c Path> {
    linked_in(checked).find(|library| library.called == name).map(|library| library.place.as_path())
}

/// Judges the path of a parameter that only reads: of the project, of a shipped library, or of one of `dependencies`, as a check of the
/// project finds them now.
pub(crate) fn judge(session: &mut Session, given: &str, parameter: &str, wanted: Wanted) -> Result<Place, CommandError> {
    if is_linked_file(given) {
        let root = session.root.clone();
        session.checked(&root)?;
    }
    judge_kept(session, given, parameter, wanted)
}

/// [`judge`], by the check of the project that the session keeps.
pub(crate) fn judge_kept(session: &Session, given: &str, parameter: &str, wanted: Wanted) -> Result<Place, CommandError> {
    if !is_linked_file(given) {
        return paths::judge(&*session.ws, &session.root, given, parameter, wanted, true);
    }
    let (name, below) = paths::linked_parts(given, parameter)?;
    let found = session.kept_root().and_then(|kept| kept.checked.checked.first()).and_then(|(checked, _)| place_in(checked, &name));
    let Some(place) = found else {
        let message = format!("`{}` is no library of `dependencies` that the project finds", labcraft_edit::cut(&name));
        return Err(CommandError::of("path.not_found", parameter, message));
    };
    paths::in_linked(&*session.ws, place, (&name, &below), parameter, wanted)
}

/// The most files, and the most folders, that `functions.list` goes through in all the libraries of `dependencies` *(proposed)*: many
/// entries can lead to one folder, and the answer holds 1,000 names.
const MAX_LISTED: usize = 5000;

/// The lists made last, each by the name and the folder of its library: the same folder can have two names.
pub(crate) type Lists = BTreeMap<(String, PathBuf), Listed>;

/// What `functions.list` gives of one library, with what its files held when it was made.
pub(crate) struct Listed {
    files: BTreeMap<PathBuf, ContentStamp>,
    entries: Vec<Entry>,
}

/// The functions and the types of the libraries of `dependencies`, and of their sub-libraries, the private ones said so and after
/// every public one, since the list is bounded: those that only another library names are of no use to the project. The check of the project was just made: what it read is not read again, and a
/// library whose files did not change since the last time is not parsed again. True when some are left out: all of them together are bounded
/// as what a check reads of them is.
pub(crate) fn entries(session: &mut Session) -> (Vec<Entry>, bool) {
    let kept = session.kept_root();
    let checked = kept.and_then(|kept| kept.checked.checked.first());
    let found: BTreeSet<(String, PathBuf)> = checked
        .iter()
        .flat_map(|(checked, _)| linked_in(checked))
        .filter(|library| library.seen)
        .map(|library| (library.called.clone(), library.place.clone()))
        .collect();
    let mut lists = Lists::new();
    let mut all = Vec::new();
    let (mut left, mut limits) = (MAX_LISTED, session.config.limits.clone());
    let mut cut = false;
    for (name, place) in found {
        if left == 0 {
            cut = true;
            break;
        }
        let shown = format!("{LINKED}{name}");
        let mut walked = walk_library(session, &place, &shown, &limits, left);
        cut |= walked.report.diagnostics().iter().any(|diagnostic| diagnostic.code() == Code::Lc0010);
        left = left.saturating_sub(walked.folders.max(walked.files.len()).max(1));
        limits.max_library_size = limits.max_library_size.saturating_sub(walked.bytes);
        let files = stamps_of(session, &walked, kept.map(|kept| &kept.checked.seen.contents));
        let key = (name, place);
        let listed = match session.linked_lists.get(&key) {
            Some(listed) if listed.files == files => listed.entries.clone(),
            _ => {
                let limits = &session.config.limits;
                let source = library_of(&*session.ws, &key.1, &shown, &mut walked, limits, None);
                source.map(|source| entries_in(&key.0, &source, limits)).unwrap_or_default()
            }
        };
        all.extend(listed.iter().cloned());
        lists.insert(key, Listed { files, entries: listed });
    }
    session.linked_lists = lists;
    all.sort_by_key(|entry| entry.private);
    (all, cut)
}

/// The files of a library of another folder and of its sub-libraries, named under `shown`, `files` at most. The project itself, when the
/// library holds it, is no part of what it offers; an entry can also lead to a folder of the project.
pub(crate) fn walk_library(session: &Session, place: &Path, shown: &str, limits: &Limits, files: usize) -> Walked {
    let mut walked = walk::walk_whole_as(&*session.ws, place, shown, limits, files);
    if place.starts_with(&session.root) {
        return walked;
    }
    let is_of_the_project = |path: &Path| path.starts_with(&session.root);
    walked.files.retain(|found| !is_of_the_project(&found.path));
    walked.refused.retain(|refused| !is_of_the_project(&refused.path));
    walked.manifests.retain(|folder| !is_of_the_project(folder));
    walked
}

/// What each file that a walk found holds, its manifests included: as `known` says, or read.
fn stamps_of(session: &Session, walked: &Walked, known: Option<&BTreeMap<PathBuf, ContentStamp>>) -> BTreeMap<PathBuf, ContentStamp> {
    let limits = &session.config.limits;
    let of_known = |path: &Path| known.and_then(|known| known.get(path)).cloned();
    let mut stamps = BTreeMap::new();
    for path in walked.files.iter().map(|found| &found.path) {
        let stamp = of_known(path).unwrap_or_else(|| walk::read_program_stamped(&*session.ws, path, limits).1);
        stamps.insert(path.clone(), stamp);
    }
    for folder in &walked.manifests {
        let path = folder.join(walk::MANIFEST);
        match of_known(&path) {
            Some(stamp) => drop(stamps.insert(path, stamp)),
            None => {
                let mut read = Vec::new();
                let _ = walk::read_manifest(&*session.ws, folder, limits, Some(&mut read));
                stamps.extend(read);
            }
        }
    }
    stamps
}

/// The entries of a library and of its sub-libraries that a `use` can name.
fn entries_in(name: &str, source: &LibrarySource, limits: &Limits) -> Vec<Entry> {
    let mut names = Interner::new();
    let mut entries = Vec::new();
    let mut pending = vec![(name.to_owned(), source)];
    while let Some((called, library)) = pending.pop() {
        let read: Vec<(File, &str)> = library
            .files
            .iter()
            .filter_map(|file| {
                let bytes = file.content.bytes()?;
                // A bug of the tool on one file hides that file alone: `check` says it.
                let read = panic::catch_unwind(AssertUnwindSafe(|| labcraft_format::read(bytes, &mut names, limits))).ok()?;
                Some((read.file?, file.shown.as_str()))
            })
            .collect();
        let files: Vec<(&File, &str)> = read.iter().map(|(file, shown)| (file, *shown)).collect();
        let manifest = library.manifest.as_ref().and_then(|text| text.as_ref().ok());
        let manifest = manifest.and_then(|text| Manifest::read(text.trim_start_matches('\u{feff}')).ok());
        let private = manifest.map(|(manifest, _)| private_of(&manifest)).unwrap_or_default();
        entries.extend(entries_of(&called, &files, &mut names, None, &private));
        for below in &library.sub_libraries {
            let segment = normalize(&below.name);
            if is_name(&segment) {
                pending.push((format!("{called}.{segment}"), below));
            }
        }
    }
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    entries
}
