//! The libraries of other folders that the project shown in the window reads (commands.md 9.12, "A change in an
//! original" and "Since last time"): the folders where its `dependencies` lead, which the app watches ([`Follow`]), and
//! what each library held when the project was last open on this computer, in `.labcraft/libraries.toml`.
//!
//! That file never fails a command, nor says anything of itself: one that does not read is as if it were not there, and
//! one that cannot be written is left.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

pub use labcraft_check::LINKED;
use labcraft_check::LibrarySource;

use crate::folders::{hash_files, leads_to};
use crate::runs::{in_place, own_folder};
use crate::session::Session;
use crate::settings::toml_in_project;
use crate::workspace::Workspace;

pub(crate) mod reading;

/// What a library is that the project only reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadOnlyKind {
    /// Shipped with LabCraft: its files never change.
    Shipped,
    /// Of another folder, by `dependencies`.
    Linked,
}

/// What holds a file that the project only reads, by its path as reports and commands give it, and the path below that:
/// `visa/open.lcf` for `<labcraft>/visa/open.lcf`. None for a file of the project.
pub fn read_only_path(path: &str) -> Option<(ReadOnlyKind, &str)> {
    let shipped = path.strip_prefix(crate::shipped::PREFIX).map(|below| (ReadOnlyKind::Shipped, below));
    shipped.or_else(|| path.strip_prefix(LINKED).map(|below| (ReadOnlyKind::Linked, below)))
}

/// The library of `dependencies`, or the sub-library of one, that holds this file: `meas.raw` for `<linked>/meas/raw/twice.lcf`.
pub(crate) fn library_of_file(file: &str) -> Option<String> {
    let (folder, _) = file.strip_prefix(LINKED)?.rsplit_once('/')?;
    Some(labcraft_types::normalize(folder).replace('/', "."))
}

/// Whether a path, as reports and commands give it, is a file of a library of `dependencies` (`<linked>/meas/read_volts.lcf`).
pub fn is_linked_file(path: &str) -> bool {
    path.starts_with(LINKED)
}

/// Whether it is a file that the project only reads: of a library of `dependencies`, or of a shipped one.
pub fn is_read_only_file(path: &str) -> bool {
    read_only_path(path).is_some()
}

/// The file, from the root.
const FILE: &str = ".labcraft/libraries.toml";
/// At most this many bytes of it are read: 256 libraries hold far less.
const MAX_FILE: u64 = 1 << 20;
const COMMENT: &str = "# Written by LabCraft: what each library of another folder held when this project was last open on this computer.\n\n";

/// What watches the folders of the libraries of other folders, in the app ([`Session::follow_linked`]).
pub trait Follow: Send {
    /// The path of an entry of `dependencies` leads to `folder`, without links, where the check found one or not
    /// (`there`): said before the check reads what it holds, so that a change made meanwhile is seen.
    fn reads(&self, folder: &Path, there: bool);
    /// The check is done: these are all the folders of the project now, and no other is to be watched.
    fn keeps(&self, folders: &BTreeSet<PathBuf>);
}

/// What one check of the project finds of these libraries.
pub struct Links<'a> {
    follow: Option<&'a dyn Follow>,
    /// The project, when what each library holds outside it is to be kept for the next opening.
    keeps: Option<&'a Path>,
    found: RefCell<Found>,
}

#[derive(Debug, Default)]
pub(crate) struct Found {
    /// Where each path of `dependencies` leads, there or not.
    folders: BTreeSet<PathBuf>,
    /// The SHA-256 of what each library and each sub-library read holds, by its name (`meas`, `meas.raw`).
    held: BTreeMap<String, String>,
    /// A library did not read whole.
    lacking: bool,
}

impl<'a> Links<'a> {
    /// What the libraries hold is kept only for a window on the root of the project: what an agent or the command line reads, the
    /// user has not seen.
    pub(crate) fn of(session: &'a Session) -> Links<'a> {
        let keeps = session.view.folder_open().filter(|folder| session.has_window && *folder == session.root);
        Links { follow: session.follow.as_deref(), keeps, found: RefCell::default() }
    }

    /// Where the `path` of an entry leads from `place`, as `crate::folders::linked_folder` found it.
    pub fn leads(&self, place: &Path, path: &str, found: Option<&Path>) {
        let there = found.is_some();
        let folder = found.map(Path::to_path_buf).or_else(|| leads_to(place, path, None).ok());
        if let (Some(follow), Some(folder)) = (self.follow, &folder) {
            follow.reads(folder, there);
        }
        self.found.borrow_mut().folders.extend(folder);
    }

    /// What was read in the folder that reports name `shown`, `None` when no library reads there.
    pub fn reads(&self, shown: &str, source: Option<&LibrarySource>) {
        let (Some(name), Some(project)) = (shown.strip_prefix(LINKED), self.keeps) else { return };
        // A path can lead to a folder of the project, which is no original.
        if source.is_some_and(|source| source.place.starts_with(project)) {
            return;
        }
        let mut found = self.found.borrow_mut();
        match source.and_then(held) {
            Some(held) => drop(found.held.insert(name.replace('/', "."), held)),
            // A `use` looks for a sub-library that may well not be there.
            None => found.lacking |= source.is_some() || !name.contains('/'),
        }
    }

    pub(crate) fn done(self) -> Found {
        let found = self.found.into_inner();
        if let Some(follow) = self.follow {
            follow.keeps(&found.folders);
        }
        found
    }
}

/// The SHA-256 of the names and the contents of the files of a library, its manifest included; `None` when one of them did
/// not read, which says nothing of what it holds.
fn held(source: &LibrarySource) -> Option<String> {
    if source.report.errors() > 0 || matches!(source.manifest, Some(Err(_))) {
        return None;
    }
    let mut hashes = Vec::new();
    hash_files(source, &mut hashes, true);
    hashes.sort();
    let listing: String = hashes.iter().map(|(file, sha)| format!("{sha}  {file}\n")).collect();
    Some(crate::revision(listing.as_bytes()))
}

/// Keeps what each library holds now, for the next time the project opens; the names of those that held something else the
/// last time, in order, which only `view.open` says. `errors`: the check has some, and an entry of `dependencies` or a `use` may
/// be wrong for a moment.
pub(crate) fn since_last_time(session: &Session, found: Found, errors: bool) -> Vec<String> {
    // Nothing found: no `dependencies`, or a manifest that does not read now, whose libraries are not forgotten.
    if found.held.is_empty() {
        return Vec::new();
    }
    let before = read(&*session.ws, &session.root);
    let changed = found.held.iter().filter(|(name, now)| before.get(*name).is_some_and(|held| held != *now));
    let changed: BTreeSet<&str> = changed.filter_map(|(name, _)| name.split('.').next()).collect();
    let changed = changed.into_iter().map(str::to_owned).collect();
    // One that is not there now, for an error, is still known when it comes back.
    let mut after = if found.lacking || errors { before.clone() } else { BTreeMap::new() };
    after.extend(found.held);
    if after != before {
        let _ = write(&*session.ws, &session.root, &after);
    }
    changed
}

/// What the file says, nothing when it is not there or does not read.
fn read(ws: &dyn Workspace, root: &Path) -> BTreeMap<String, String> {
    let doc = toml_in_project(ws, root, FILE, MAX_FILE).ok().flatten().unwrap_or_default();
    let libraries = doc.get("libraries").and_then(toml_edit::Item::as_table_like);
    let entries = libraries.into_iter().flat_map(toml_edit::TableLike::iter);
    entries.filter_map(|(name, held)| Some((name.to_owned(), held.as_str()?.to_owned()))).collect()
}

/// Writes the file, never through a link that leads out of the project.
fn write(ws: &dyn Workspace, root: &Path, held: &BTreeMap<String, String>) -> Option<()> {
    own_folder(ws, root).ok()?;
    let path = root.join(FILE);
    if ws.link_metadata(&path).is_ok() && !in_place(ws, root, FILE) {
        return None;
    }
    let table: toml_edit::Table = held.iter().map(|(name, held)| (name.as_str(), toml_edit::value(held.as_str()))).collect();
    let mut doc = toml_edit::DocumentMut::new();
    doc.insert("libraries", toml_edit::Item::Table(table));
    ws.write(&path, format!("{COMMENT}{doc}").as_bytes()).ok()
}

#[cfg(test)]
mod tests;
