//! A step that makes or renames a folder beside its files (architecture 12.5): written, undone and done again whole, or not at all. A
//! folder is renamed on the disk at once, with all it holds, and one that is not empty is never removed.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::{bytes_now, record_step, write_changes};
use crate::error::CommandError;
use crate::history::{Author, Change, Folder, FolderChange, Step, path_moved, shown_moved};
use crate::session::Session;
use crate::workspace::{Entry, Kind, Metadata, Read, Workspace};

/// Does a step, and records it: its folder, then its files. When the system refuses one, all of it is given back.
pub(super) fn write_step(
    session: &mut Session,
    author: &Author,
    label: &str,
    folder: Option<FolderChange>,
    changes: Vec<Change>,
) -> Result<Option<u64>, CommandError> {
    forwards(session, folder.as_ref(), &changes)?;
    follow(session, folder.as_ref(), false);
    let step = record_step(session, author, label.to_owned(), changes);
    if let (Some(number), Some(folder)) = (step, folder) {
        session.history.mark_folder(number, folder);
    }
    Ok(step)
}

/// Writes the files of a step again, for redo.
pub(super) fn redo(session: &mut Session, step: &Step) -> Result<(), CommandError> {
    if step.folder.is_none() {
        return write_changes(session, &step.changes, false);
    }
    forwards(session, step.folder.as_ref(), &step.changes)?;
    follow(session, step.folder.as_ref(), false);
    Ok(())
}

/// Takes a step back: its files, then its folder. The folders it had made and that stay, since they hold something else now.
pub(super) fn undo(session: &mut Session, step: &Step) -> Result<Vec<String>, CommandError> {
    let Some(folder) = &step.folder else { return write_changes(session, &step.changes, true).map(|()| Vec::new()) };
    if let Err(error) = write_changes(session, &step.changes, true) {
        return Err(given_back(session, &step.changes, false, error));
    }
    let mut left = Vec::new();
    match folder {
        FolderChange::Made(folders) => left = remove(session, folders),
        FolderChange::Renamed { from, to } => {
            if let Err(error) = rename(session, to, from) {
                return Err(given_back(session, &step.changes, false, error));
            }
        }
    }
    follow(session, Some(folder), true);
    Ok(left)
}

fn forwards(session: &mut Session, folder: Option<&FolderChange>, changes: &[Change]) -> Result<(), CommandError> {
    match folder {
        None => {}
        Some(FolderChange::Made(folders)) => {
            if let Some(last) = folders.last()
                && let Err(error) = session.ws.create_folders(&last.path)
            {
                remove(session, folders);
                return Err(crate::files::unwritable("path", &last.shown, &error));
            }
        }
        Some(FolderChange::Renamed { from, to }) => rename(session, from, to)?,
    }
    let Err(error) = write_changes(session, changes, false) else { return Ok(()) };
    let error = given_back(session, changes, true, error);
    Err(match folder {
        None => error,
        Some(FolderChange::Made(folders)) => {
            remove(session, folders);
            error
        }
        Some(FolderChange::Renamed { from, to }) => match rename(session, to, from) {
            Ok(()) => error,
            Err(_) => {
                // It stays under its new name, and what shows its files follows it there.
                follow(session, folder, false);
                CommandError {
                    message: format!("{}; the folder `{}` could not take its name `{}` back", error.message, to.shown, from.shown),
                    ..error
                }
            }
        },
    })
}

/// Gives the files of a step back, once the system refused one of them: what they held before the step, or after it. The error, with
/// the files that the system does not let go back.
fn given_back(session: &mut Session, changes: &[Change], before: bool, error: CommandError) -> CommandError {
    let mut lost = Vec::new();
    for change in changes {
        let wanted = if before { &change.before } else { &change.after };
        let holds = bytes_now(session, &change.path).is_ok_and(|now| now.as_deref() == wanted.as_deref());
        if !holds && write_changes(session, std::slice::from_ref(change), before).is_err() {
            lost.push(format!("`{}`", change.shown));
        }
    }
    if lost.is_empty() {
        return error;
    }
    CommandError { message: format!("{}; what these files held could not be given back: {}", error.message, lost.join(", ")), ..error }
}

/// Renames a folder on the disk, and what the session knows of its files.
fn rename(session: &mut Session, from: &Folder, to: &Folder) -> Result<(), CommandError> {
    session.forget();
    session.ws.rename(&from.path, &to.path).map_err(|error| {
        let why = crate::walk::io_text(&error);
        CommandError::of("file.unwritable", "folder", format!("the folder `{}` cannot be renamed `{}`: {why}", from.shown, to.shown))
    })?;
    session.known.folder_renamed(from, to);
    for (shown, _) in &mut session.wrote_now {
        if let Some(moved) = shown_moved(shown, &from.shown, &to.shown) {
            *shown = moved;
        }
    }
    Ok(())
}

/// Removes the folders made that hold nothing, the last made first. Those that stay.
fn remove(session: &mut Session, folders: &[Folder]) -> Vec<String> {
    session.forget();
    let stays = |folder: &&Folder| session.ws.remove_folder(&folder.path).is_err() && session.ws.link_metadata(&folder.path).is_ok();
    folders.iter().rev().filter(stays).map(|folder| folder.shown.clone()).collect()
}

/// The tabs, the windows and the folder open follow a folder renamed.
fn follow(session: &mut Session, folder: Option<&FolderChange>, backwards: bool) {
    match folder {
        Some(FolderChange::Renamed { from, to }) if backwards => session.view.folder_renamed(to, from),
        Some(FolderChange::Renamed { from, to }) => session.view.folder_renamed(from, to),
        _ => {}
    }
}

/// The changes of a step with their files where they are before it: in the folder that it renames, under its old name.
pub(super) fn before_the_step(step: &Step) -> Vec<Change> {
    let Some(FolderChange::Renamed { from, to }) = &step.folder else { return step.changes.clone() };
    moved(step.changes.clone(), to, from)
}

/// The changes with their files where they are once the folder `from` is `to`.
pub(super) fn moved(mut changes: Vec<Change>, from: &Folder, to: &Folder) -> Vec<Change> {
    for change in &mut changes {
        if let Some(path) = path_moved(&change.path, &from.path, &to.path) {
            change.path = path;
        }
        if let Some(shown) = shown_moved(&change.shown, &from.shown, &to.shown) {
            change.shown = shown;
        }
    }
    changes
}

/// Whether the folder of a step is where the step left it, or for redo where it found it: another program may have moved it, or made
/// one in its place.
pub(super) fn is_in_place(session: &Session, step: &Step, backwards: bool) -> bool {
    let Some((held, free)) = moves(step, backwards) else { return true };
    let is_folder = |path: &Path| session.ws.metadata(path).is_ok_and(|found| found.kind == Kind::Folder);
    is_folder(&held.path) && is_free(session, &free.path, &held.path)
}

/// Whether nothing is at `path`, but for `except` itself under another spelling of its name (its case, on Windows and macOS).
pub(super) fn is_free(session: &Session, path: &Path, except: &Path) -> bool {
    session.ws.link_metadata(path).is_err()
        || session.ws.canonicalize(path).ok().is_some_and(|found| session.ws.canonicalize(except).ok() == Some(found))
}

/// The report of the check of the root before a step that moves a folder, `from` then `to`, its files named as after the step: what the
/// step leaves as it was is not said to change.
pub(super) fn document_before(session: &mut Session, moves: Option<(&Folder, &Folder)>) -> Result<Value, CommandError> {
    let mut document = session.root_check_document()?;
    if let Some((from, to)) = moves {
        moved_document(&mut document, from, to);
    }
    Ok(document)
}

/// The folder that a step renames, where it is and what it becomes.
pub(super) fn moves(step: &Step, backwards: bool) -> Option<(&Folder, &Folder)> {
    match &step.folder {
        Some(FolderChange::Renamed { from, to }) => Some(if backwards { (to, from) } else { (from, to) }),
        _ => None,
    }
}

fn moved_document(document: &mut Value, from: &Folder, to: &Folder) {
    match document {
        Value::Object(map) => {
            for (key, value) in map {
                match value {
                    Value::String(file) if key == "file" => {
                        if let Some(moved) = shown_moved(file, &from.shown, &to.shown) {
                            *file = moved;
                        }
                    }
                    value => moved_document(value, from, to),
                }
            }
        }
        Value::Array(list) => list.iter_mut().for_each(|value| moved_document(value, from, to)),
        _ => {}
    }
}

/// The files as they would be with a folder renamed, which the check reads before anything is written. It writes nothing.
pub(super) struct Moved<'a> {
    pub inner: &'a dyn Workspace,
    pub from: &'a Path,
    pub to: &'a Path,
}

impl Moved<'_> {
    /// Where what this path would name is now.
    fn now(&self, path: &Path) -> io::Result<PathBuf> {
        match path_moved(path, self.to, self.from) {
            Some(now) => Ok(now),
            None if path.starts_with(self.from) => Err(io::Error::from(io::ErrorKind::NotFound)),
            None => Ok(path.to_path_buf()),
        }
    }
}

impl Workspace for Moved<'_> {
    fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
        let real = self.inner.canonicalize(&self.now(path)?)?;
        Ok(path_moved(&real, self.from, self.to).unwrap_or(real))
    }
    fn absolute(&self, path: &Path) -> io::Result<PathBuf> {
        self.inner.absolute(path)
    }
    fn current(&self) -> Option<PathBuf> {
        self.inner.current()
    }
    fn metadata(&self, path: &Path) -> io::Result<Metadata> {
        self.inner.metadata(&self.now(path)?)
    }
    fn link_metadata(&self, path: &Path) -> io::Result<Metadata> {
        self.inner.link_metadata(&self.now(path)?)
    }
    fn read_dir(&self, path: &Path, each: &mut dyn FnMut(io::Result<Entry>)) -> io::Result<()> {
        let holds_it = self.from.parent() == Some(path);
        self.inner.read_dir(&self.now(path)?, &mut |entry| {
            each(entry.map(|entry| match self.to.file_name() {
                Some(name) if holds_it && self.from.file_name() == Some(entry.name.as_os_str()) => Entry { name: name.to_owned(), ..entry },
                _ => entry,
            }));
        })
    }
    fn read(&self, path: &Path, max: u64) -> io::Result<Read> {
        self.inner.read(&self.now(path)?, max)
    }
    fn write(&self, _: &Path, _: &[u8]) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
    fn create_folders(&self, _: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
    fn rename(&self, _: &Path, _: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
    fn remove_file(&self, _: &Path) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }
}
