//! The check that the session keeps (`docs/commands.md`, 6.2; decisions of the owner, 2026-11-10): the last report of
//! each folder, with what that check saw. When nothing changed, the report is given at once; when something did, the
//! whole folder is checked again, so the answer is always the one a full check gives. Keeping work library by library
//! is for later, when a measure asks for it.
//!
//! What a check saw is noted while it runs, so that a file changed while the check reads it is seen next time: the files
//! the walk of the folder found or refused, and what it said; the folders of `--lib-path` that could be listed; for each
//! library looked for under them, the folder found under each, and the files there; where each path of `dependencies` leads,
//! and each library read there; the `labcraft.toml` of each folder
//! that holds a file, there or not (`docs/cli.md`, section 3), and of those that hold a library found elsewhere; and for each file read, the SHA-256
//! of its bytes, the size that refused it, or the error of the system. A command that reports a check looks again the
//! same way, reading every file, and compares. Size and time of change would be cheaper, but a file rewritten with the
//! same size within one tick of the clock of the file system keeps both, and the report would be wrong.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use labcraft_types::{Code, Limits, Report, normalize};

use crate::folders::{FoldersChecked, Under, holders, linked_folder, locate, readable_lib_paths};
use crate::walk::{self, ContentStamp, Walked, read_program_stamped};
use crate::workspace::Workspace;

/// A folder of a library under one `--lib-path`, the files a walk of it found or refused and what it said; or why the
/// search could not tell.
type Located = Result<Option<(PathBuf, Vec<PathBuf>, Vec<(Code, String)>)>, String>;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Seen {
    /// The files that the walk found or refused, in order.
    pub listing: Vec<PathBuf>,
    /// What the walk said, by code and file.
    pub said: Vec<(Code, String)>,
    /// The folders of `--lib-path` that could be listed.
    pub lib_paths: Vec<PathBuf>,
    /// Each library looked for, and what is under each folder of `lib_paths` by its name.
    pub libraries: BTreeMap<String, Vec<Located>>,
    /// Where each path of `dependencies` leads, by the folder of its manifest: its folder, or why there is none.
    pub links: BTreeMap<(PathBuf, String), Result<PathBuf, String>>,
    /// Each library looked for down from a folder outside the one checked.
    pub under: BTreeMap<Under, Located>,
    /// What each read saw.
    pub contents: BTreeMap<PathBuf, ContentStamp>,
}

impl Seen {
    pub fn of_walk(walked: &Walked) -> Seen {
        let mut listing: Vec<PathBuf> =
            walked.files.iter().map(|found| found.path.clone()).chain(walked.refused.iter().map(|refused| refused.path.clone())).collect();
        listing.sort();
        let said = walked.report.diagnostics().iter().map(|diagnostic| (diagnostic.code(), diagnostic.file.clone())).collect();
        Seen { listing, said, ..Seen::default() }
    }

    /// The programs directly in the folder of a library looked for by `dependencies`, read or not, as reports name them: `shown` is that of
    /// the folder, `<linked>/meas`.
    pub fn programs_in(&self, shown: &str) -> Vec<String> {
        let mut programs = Vec::new();
        for (under, located) in &self.under {
            let Ok(Some((folder, listing, _))) = located else { continue };
            if normalize(&under.shown_at(folder)) == shown {
                let directly = listing.iter().filter(|path| path.parent() == Some(folder) && walk::has_program_extension(path));
                programs.extend(directly.map(|path| under.shown_at(path)));
            }
        }
        programs
    }

    /// Whether all that this saw of the libraries outside the folder given is so in `now`, which looked at these and maybe at more.
    pub fn is_still_in(&self, now: &Seen) -> bool {
        fn holds<K: Ord, V: PartialEq>(before: &BTreeMap<K, V>, now: &BTreeMap<K, V>) -> bool {
            before.iter().all(|(key, saw)| now.get(key) == Some(saw))
        }
        holds(&self.libraries, &now.libraries)
            && holds(&self.links, &now.links)
            && holds(&self.under, &now.under)
            && holds(&self.contents, &now.contents)
    }
}

/// What is under each folder of `lib_paths` by this name, and what a read of each file found there sees: the check reads
/// those of one of them, and a session reads them all, so that each side notes the same.
pub fn look_for(
    ws: &dyn Workspace,
    lib_paths: &[PathBuf],
    name: &str,
    current: Option<&Path>,
    limits: &Limits,
) -> (Vec<Located>, Vec<(PathBuf, ContentStamp)>) {
    let mut read = Vec::new();
    let located = lib_paths
        .iter()
        .map(|lib_path| {
            let folder = match locate(ws, lib_path, name) {
                Ok(Some(folder)) => folder,
                Ok(None) => return Ok(None),
                Err(diagnostic) => return Err(diagnostic.message),
            };
            let walked = walk::walk_alone(ws, &folder, current, limits);
            let real = ws.canonicalize(&folder).unwrap_or_else(|_| folder.clone());
            Ok(Some(seen_there(ws, folder, &real, name.split('.').count(), walked, limits, &mut read)))
        })
        .collect();
    (located, read)
}

/// As [`look_for`], for a library looked for down from a folder outside the one checked.
pub fn look_under(ws: &dyn Workspace, under: &Under, limits: &Limits) -> (Located, Vec<(PathBuf, ContentStamp)>) {
    let mut read = Vec::new();
    let located = match under.folder(ws) {
        Ok(Some(folder)) => {
            let segments = if under.rest.is_empty() { 0 } else { under.rest.split('.').count() };
            let walked = walk::walk_as(ws, &folder, &under.shown_at(&folder), limits);
            Ok(Some(seen_there(ws, folder.clone(), &folder, segments, walked, limits, &mut read)))
        }
        Ok(None) => Ok(None),
        Err(diagnostic) => Err(diagnostic.message),
    };
    (located, read)
}

/// What a walk of `folder`, `real` without links, found, with what a read of each file there and of each manifest sees.
fn seen_there(
    ws: &dyn Workspace,
    folder: PathBuf,
    real: &Path,
    segments: usize,
    walked: Walked,
    limits: &Limits,
    read: &mut Vec<(PathBuf, ContentStamp)>,
) -> (PathBuf, Vec<PathBuf>, Vec<(Code, String)>) {
    read.extend(walked.files.iter().map(|found| (found.path.clone(), read_program_stamped(ws, &found.path, limits).1)));
    let mut listing: Vec<PathBuf> = walked.reached().collect();
    if !listing.is_empty() {
        let _ = walk::read_manifest(ws, real, limits, Some(&mut *read));
        let _ = holders(ws, real, segments, limits, Some(read));
    }
    let said = walked.report.diagnostics().iter().map(|diagnostic| (diagnostic.code(), diagnostic.file.clone())).collect();
    listing.sort();
    (folder, listing, said)
}

/// Looks again as the check of `folder` did, reading every file it would read.
fn look_again(ws: &dyn Workspace, folder: &Path, lib_paths: &[PathBuf], before: &Seen, current: Option<&Path>, limits: &Limits) -> Seen {
    let walked = walk::walk(ws, std::slice::from_ref(&folder.to_path_buf()), current, limits);
    let mut seen = Seen::of_walk(&walked);
    // The manifest of each folder that holds a file or a manifest, as `folders::library_of` reads it.
    let folders: BTreeSet<PathBuf> = walked
        .files
        .iter()
        .map(|found| &found.path)
        .chain(walked.refused.iter().map(|refused| &refused.path))
        .filter_map(|path| path.parent().map(Path::to_path_buf))
        .chain(walked.manifests.iter().cloned())
        .collect();
    let mut stamps = Vec::new();
    for folder in folders {
        let _ = walk::read_manifest(ws, &folder, limits, Some(&mut stamps));
    }
    seen.contents.extend(stamps);
    let read: Vec<PathBuf> = walked.files.into_iter().map(|found| found.path).collect();
    let mut scratch = Report::for_limits(limits);
    seen.lib_paths = readable_lib_paths(ws, std::slice::from_ref(&folder.to_path_buf()), lib_paths, current, &mut scratch);
    let lib_paths = std::mem::take(&mut seen.lib_paths);
    look_at_libraries_again(ws, &lib_paths, before, current, limits, &mut seen);
    seen.lib_paths = lib_paths;
    for path in read {
        let stamp = read_program_stamped(ws, &path, limits).1;
        seen.contents.insert(path, stamp);
    }
    seen
}

/// Looks again, into `seen`, at the libraries that a check looked for outside the folder given: under `lib_paths`, and by `dependencies`.
/// One that `seen` holds already is not looked at twice.
pub fn look_at_libraries_again(ws: &dyn Workspace, lib_paths: &[PathBuf], before: &Seen, current: Option<&Path>, limits: &Limits, seen: &mut Seen) {
    for name in before.libraries.keys() {
        if seen.libraries.contains_key(name) {
            continue;
        }
        let (found, stamps) = look_for(ws, lib_paths, name, current, limits);
        seen.contents.extend(stamps);
        seen.libraries.insert(name.clone(), found);
    }
    for (place, path) in before.links.keys() {
        if seen.links.contains_key(&(place.clone(), path.clone())) {
            continue;
        }
        seen.links.insert((place.clone(), path.clone()), linked_folder(ws, place, path, current));
    }
    for under in before.under.keys() {
        if seen.under.contains_key(under) {
            continue;
        }
        let (found, stamps) = look_under(ws, under, limits);
        seen.contents.extend(stamps);
        seen.under.insert(under.clone(), found);
    }
}

/// A check kept, and what it saw.
pub struct Kept {
    pub checked: FoldersChecked,
}

impl Kept {
    pub fn take(checked: FoldersChecked) -> Kept {
        Kept { checked }
    }

    /// Whether it still says what a check of the files would say now: what it saw is what one would see.
    pub fn holds(&self, ws: &dyn Workspace, folder: &Path, lib_paths: &[PathBuf], current: Option<&Path>, limits: &Limits) -> bool {
        let seen = &self.checked.seen;
        look_again(ws, folder, lib_paths, seen, current, limits) == *seen
    }
}
