//! What each call asks of the system, as the `Blocking` work of the call (`docs/architecture.md`, 10.6): on a thread of the
//! pool in real time, on the thread of the run in deterministic mode. The call holds the keys of what it touches meanwhile,
//! so that within a run it is atomic on its file (io.md 5). Nothing stays open after it: an abort leaves no file open, and a
//! write in progress ends or does not happen.

use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use labcraft_runtime::io::INVALID_TEXT;
use labcraft_runtime::native::NativeOutcome;
use labcraft_runtime::{VALUE_COST, Value};

use crate::place::Target;
use crate::run::Kind;
use crate::{DENIED, EXISTS, NOT_EMPTY, NOT_FOUND};

/// What the reads of a run took of its memory, shared by its calls: `ever`, every byte they ever took, and `held`, what
/// they hold now, which goes back as each call ends.
#[derive(Debug, Default)]
struct Taken {
    ever: u64,
    held: u64,
}

/// The memory the reads of a run take, so that reads together in real time stay within the room of the run (`LC8005`
/// otherwise): a read takes the bytes it will make before it reads them.
#[derive(Clone, Debug, Default)]
pub(crate) struct Reserved(Arc<Mutex<Taken>>);

impl Reserved {
    fn lock(&self) -> MutexGuard<'_, Taken> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The room of a call, as the step that starts its work sees it: `left`, the memory left to the run then, and the mark
    /// from which it counts what reads take after it.
    pub(crate) fn room(&self, left: u64) -> Room {
        let taken = self.lock();
        Room { left, mark: taken.ever.saturating_sub(taken.held), reserved: self.clone() }
    }
}

/// The room of one call. What it may take is `left` less what the reads held when it was seen and everything they took
/// since, given back or not: a value that a read gave back may not be counted by the run yet when this call looks, so
/// this errs on the side of the fault, never of the memory.
#[derive(Debug)]
pub(crate) struct Room {
    pub left: u64,
    mark: u64,
    reserved: Reserved,
}

impl Room {
    /// Takes `more` bytes, when they fit.
    fn take(&self, more: u64) -> bool {
        let mut taken = self.reserved.lock();
        let since = taken.ever.saturating_sub(self.mark);
        if more > self.left.saturating_sub(since) {
            return false;
        }
        taken.ever = taken.ever.saturating_add(more);
        taken.held = taken.held.saturating_add(more);
        true
    }

    /// Takes `size` bytes for a read, held until the call ends.
    fn hold(&self, size: u64) -> Option<Held> {
        self.take(size).then(|| Held { reserved: self.reserved.clone(), size })
    }
}

/// Bytes a read holds of the memory of the run, given back when it is dropped: as its call ends, or when the run drops what
/// the work of a call it abandoned returned.
#[derive(Debug)]
pub(crate) struct Held {
    reserved: Reserved,
    size: u64,
}

impl Held {
    /// Takes `more` bytes besides, when they fit in `room`.
    fn grow(&mut self, room: &Room, more: u64) -> bool {
        let fits = room.take(more);
        if fits {
            self.size = self.size.saturating_add(more);
        }
        fits
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        let mut taken = self.reserved.lock();
        taken.held = taken.held.saturating_sub(self.size);
    }
}

/// What the work of a call returned: its outcome, and what a read holds of the memory of the run until the call ends.
pub(crate) struct Worked {
    pub outcome: NativeOutcome,
    pub held: Option<Held>,
}

/// The work of a call on its paths, resolved: `data` is what a write or an append writes, and a read takes its bytes from
/// `room`.
pub(crate) fn work(kind: Kind, targets: &[Target], data: &[u8], room: &Room) -> Worked {
    let outcome = match (kind, targets) {
        (Kind::ReadText | Kind::ReadBytes, [target]) => return read(&target.path, &target.given, room, kind == Kind::ReadText),
        (Kind::Write, [target]) => write(&target.path, &target.given, data),
        (Kind::Append, [target]) => append(&target.path, &target.given, data),
        (Kind::Exists, [target]) => exists(&target.path, &target.given),
        (Kind::List, [target]) => list(&target.path, &target.given, room.left),
        (Kind::CreateFolder, [target]) => create_folder(&target.path, &target.given),
        (Kind::Delete, [target]) => delete(&target.path, &target.given),
        (Kind::Rename, [from, to]) => rename(&from.path, &from.given, &to.path, &to.given),
        _ => failed(DENIED, "a call whose paths are not those of its function".to_owned()),
    };
    Worked { outcome, held: None }
}

/// A call that ends with no output but its `err`, none.
fn done() -> NativeOutcome {
    NativeOutcome::Outputs(vec![Value::NONE])
}

/// The error of the system, in the category of libs/file and with its code (io.md 7): a folder missing on the way is not
/// found, as Windows says it; whatever else the system refuses is `file.denied`.
fn system(error: &std::io::Error, given: &str) -> NativeOutcome {
    let category = match error.kind() {
        ErrorKind::NotFound | ErrorKind::NotADirectory => NOT_FOUND,
        ErrorKind::AlreadyExists => EXISTS,
        ErrorKind::DirectoryNotEmpty => NOT_EMPTY,
        _ => DENIED,
    };
    NativeOutcome::Fail { category, code: error.raw_os_error().map_or(0, i64::from), message: format!("`{given}`: {error}") }
}

fn failed(category: &'static str, message: String) -> NativeOutcome {
    NativeOutcome::Fail { category, code: 0, message }
}

/// `LC8005`: what the call would make passes the memory left to the run.
fn too_large(given: &str, size: u64, room: u64) -> NativeOutcome {
    NativeOutcome::Memory(format!(
        "`{given}` would make a value of {size} bytes, beyond the {room} bytes of memory left to the run (--max-memory, cli.md 6.2)"
    ))
}

/// The bytes of the file, if the run can hold them as a value, cost included, with the reads in flight: the bytes are
/// taken from the room before they are read, and as they come if the file grew since its length was read.
fn read_whole(path: &Path, given: &str, room: &Room) -> Result<(Vec<u8>, Held), NativeOutcome> {
    let mut file = fs::File::open(path).map_err(|error| system(&error, given))?;
    let length = file.metadata().map_err(|error| system(&error, given))?.len();
    // What a value costs before its bytes (cli.md 6.2): a text read whole costs that and its length.
    let size = length.saturating_add(VALUE_COST);
    let mut held = room.hold(size).ok_or_else(|| too_large(given, size, room.left))?;
    let mut data = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
    (&mut file).take(length).read_to_end(&mut data).map_err(|error| system(&error, given))?;
    let mut chunk = vec![0_u8; 64 * 1024];
    loop {
        let read = file.read(&mut chunk).map_err(|error| system(&error, given))?;
        let Some(more) = chunk.get(..read).filter(|more| !more.is_empty()) else { break };
        let count = u64::try_from(more.len()).unwrap_or(u64::MAX);
        if !held.grow(room, count) {
            return Err(too_large(given, held.size.saturating_add(count), room.left));
        }
        data.extend_from_slice(more);
    }
    Ok((data, held))
}

/// The file read whole, as bytes, or as UTF-8 text with a byte order mark at its start removed and its line endings as
/// they are. The value is made from the bytes read, so the run holds them twice for that moment.
fn read(path: &Path, given: &str, room: &Room, text: bool) -> Worked {
    let (data, held) = match read_whole(path, given, room) {
        Ok(read) => read,
        Err(outcome) => return Worked { outcome, held: None },
    };
    let outcome = if text {
        const MARK: &[u8] = b"\xEF\xBB\xBF";
        let (mark, text) = match data.strip_prefix(MARK) {
            Some(text) => (MARK.len(), text),
            None => (0, data.as_slice()),
        };
        match std::str::from_utf8(text) {
            Ok(text) => NativeOutcome::Outputs(vec![Value::string(text), Value::NONE]),
            Err(error) => {
                let at = mark + error.valid_up_to();
                failed(INVALID_TEXT, format!("`{given}` is not UTF-8 text: the byte at {at} from the start of the file is not"))
            }
        }
    } else {
        NativeOutcome::Outputs(vec![Value::Bytes(Arc::from(data)), Value::NONE])
    };
    Worked { outcome, held: Some(held) }
}

/// The number of the next temporary file of the process, so that two never share a name.
static NEXT: AtomicU64 = AtomicU64::new(0);

/// Creates the file or replaces it whole, at once (io.md 5): the bytes go to a new file of the same folder, which then takes
/// the place of the old one, so that a reader sees the old file or the new one. The folder must exist.
pub(crate) fn write(path: &Path, given: &str, data: &[u8]) -> NativeOutcome {
    let (Some(folder), Some(_)) = (path.parent(), path.file_name()) else {
        return failed(DENIED, format!("`{given}` names no file"));
    };
    // A file there already: the system must let it be written, as an open for writing would ask, and the new one keeps its
    // permissions.
    let existing = match fs::metadata(path) {
        Ok(metadata) => {
            if let Err(error) = OpenOptions::new().write(true).open(path) {
                return system(&error, given);
            }
            Some(metadata.permissions())
        }
        Err(error) if matches!(error.kind(), ErrorKind::NotFound) => None,
        Err(error) => return system(&error, given),
    };
    // A name of its own, hidden, which another process could hold already: a few tries.
    let mut attempt = 0;
    let (temporary, mut file) = loop {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        // Short, whatever the length of the name of the file, so that a file of a long name is written too.
        let temporary = folder.join(format!(".labcraft-write.{}-{number}", std::process::id()));
        match OpenOptions::new().write(true).create_new(true).open(&temporary) {
            Ok(file) => break (temporary, file),
            Err(error) if error.kind() == ErrorKind::AlreadyExists && attempt < 16 => attempt += 1,
            Err(error) => return system(&error, given),
        }
    };
    // On the disk before it takes the place of the old one (decision of the owner, 2026-11-29): a crash then leaves the old
    // file, or the new one whole, and perhaps the temporary file; the folder itself is not synced.
    let written = file.write_all(data).and_then(|()| file.sync_all());
    drop(file);
    if let Err(error) = written {
        let _ = fs::remove_file(&temporary);
        return system(&error, given);
    }
    if let Some(permissions) = existing {
        let _ = fs::set_permissions(&temporary, permissions);
    }
    if let Err(error) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return system(&error, given);
    }
    done()
}

/// Adds at the end, creating the file if it does not exist; all of it or nothing: on a failure, the file is cut back to its
/// length before, or removed when the call created it.
fn append(path: &Path, given: &str, data: &[u8]) -> NativeOutcome {
    let (mut file, created) = match OpenOptions::new().append(true).open(path) {
        Ok(file) => (file, false),
        Err(error) if error.kind() == ErrorKind::NotFound => match OpenOptions::new().append(true).create_new(true).open(path) {
            Ok(file) => (file, true),
            // Another program made it meanwhile: it is appended to as it is.
            Err(error) if error.kind() == ErrorKind::AlreadyExists => match OpenOptions::new().append(true).open(path) {
                Ok(file) => (file, false),
                Err(error) => return system(&error, given),
            },
            Err(error) => return system(&error, given),
        },
        Err(error) => return system(&error, given),
    };
    let before = match file.metadata() {
        Ok(metadata) => metadata.len(),
        Err(error) => return system(&error, given),
    };
    let written = file.write_all(data).and_then(|()| file.flush());
    drop(file);
    if let Err(error) = written {
        if created {
            let _ = fs::remove_file(path);
        } else {
            // An append handle may not cut the file on Windows: another handle does.
            let _ = OpenOptions::new().write(true).open(path).and_then(|file| file.set_len(before));
        }
        return system(&error, given);
    }
    done()
}

/// Whether the path is there, and is a folder, what a link leads to; a path that is not there is no error.
fn exists(path: &Path, given: &str) -> NativeOutcome {
    match fs::metadata(path) {
        Ok(metadata) => NativeOutcome::Outputs(vec![Value::Bool(true), Value::Bool(metadata.is_dir()), Value::NONE]),
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            NativeOutcome::Outputs(vec![Value::Bool(false), Value::Bool(false), Value::NONE])
        }
        Err(error) => system(&error, given),
    }
}

/// The names of the files and of the folders directly in the folder, each in code point order; a link as what it leads to,
/// one that leads nowhere among the files. A name that is not UTF-8 is given with U+FFFD in place of what is not.
fn list(path: &Path, given: &str, room: u64) -> NativeOutcome {
    let entries = match fs::read_dir(path) {
        Ok(entries) => entries,
        Err(error) => return system(&error, given),
    };
    let (mut files, mut folders) = (Vec::new(), Vec::new());
    // Two arrays and the error, then each name: no more than the run can hold.
    let mut size = 3 * VALUE_COST;
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(error) => return system(&error, given),
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        size = size.saturating_add(VALUE_COST).saturating_add(u64::try_from(name.len()).unwrap_or(u64::MAX));
        if size > room {
            return too_large(given, size, room);
        }
        // A link counts as what it leads to, one that leads nowhere as a file.
        let folder = match entry.file_type() {
            Ok(kind) if kind.is_symlink() => fs::metadata(entry.path()).is_ok_and(|metadata| metadata.is_dir()),
            Ok(kind) => kind.is_dir(),
            Err(error) => return system(&error, given),
        };
        if folder {
            folders.push(name);
        } else {
            files.push(name);
        }
    }
    files.sort_unstable();
    folders.sort_unstable();
    let array = |names: Vec<String>| Value::array(names.into_iter().map(Value::string).collect());
    NativeOutcome::Outputs(vec![array(files), array(folders), Value::NONE])
}

/// The folder and those above it that are missing; one that exists is no error. A file in its place, or in the place of a
/// folder above it, is `file.exists` on every system, whose message names it (decision of the owner, 2026-11-29).
fn create_folder(path: &Path, given: &str) -> NativeOutcome {
    let Err(error) = fs::create_dir_all(path) else { return done() };
    match deepest_there(path) {
        Some(there) if !there.is_dir() => {
            failed(EXISTS, format!("`{given}`: `{}` is a file, not a folder", labcraft_runtime::io::plain(there).display()))
        }
        _ => system(&error, given),
    }
}

/// The deepest start of `path` that is there, found by halves as `runtime::io::real_form` finds the part that exists.
fn deepest_there(path: &Path) -> Option<&Path> {
    let mut starts: Vec<&Path> = path.ancestors().collect();
    starts.reverse();
    let there = |at: usize| starts.get(at).filter(|start| !start.as_os_str().is_empty() && fs::metadata(start).is_ok()).copied();
    let last = starts.len().saturating_sub(1);
    if let Some(whole) = there(last) {
        return Some(whole);
    }
    let (mut found, mut known, mut missing) = (there(0), 0, last);
    while missing - known > 1 {
        let middle = known + (missing - known) / 2;
        match there(middle) {
            Some(start) => (found, known) = (Some(start), middle),
            None => missing = middle,
        }
    }
    found
}

/// Moves a file or a folder; one at `to` already is `file.exists`, and nothing changes, but `from` itself under another
/// case on a system that ignores case, which the rename gives that case. Across volumes it is `file.denied` (decision of
/// the owner, 2026-11-29): it never copies.
fn rename(from: &Path, from_given: &str, to: &Path, to_given: &str) -> NativeOutcome {
    match fs::symlink_metadata(to) {
        Ok(_) if !same_entry(from, to) => return failed(EXISTS, format!("`{to_given}` exists already: nothing is renamed")),
        Ok(_) => {}
        Err(error) if matches!(error.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {}
        Err(error) => return system(&error, to_given),
    }
    match fs::rename(from, to) {
        Ok(()) => done(),
        Err(error) if error.kind() == ErrorKind::CrossesDevices => NativeOutcome::Fail {
            category: DENIED,
            code: error.raw_os_error().map_or(0, i64::from),
            message: format!("`{from_given}` to `{to_given}`: a rename moves within one volume only, and these are on two ({error})"),
        },
        Err(error) => system(&error, if fs::symlink_metadata(from).is_ok() { to_given } else { from_given }),
    }
}

/// Whether `to`, which is there, is `from` itself named in another case: one folder, names that differ by their case only,
/// and no entry of that folder named `to` exactly (on a system that keeps case apart, `to` would be another entry).
fn same_entry(from: &Path, to: &Path) -> bool {
    let (Some(folder), Some(from_name), Some(to_name)) = (from.parent(), from.file_name(), to.file_name()) else { return false };
    if to.parent() != Some(folder) || from_name == to_name || from_name.to_string_lossy().to_lowercase() != to_name.to_string_lossy().to_lowercase() {
        return false;
    }
    fs::read_dir(folder).is_ok_and(|mut entries| !entries.any(|entry| entry.is_ok_and(|entry| entry.file_name() == to_name)))
}

/// Removes a file, a link or an empty folder; a folder that holds something is `file.not_empty`.
fn delete(path: &Path, given: &str) -> NativeOutcome {
    let kind = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata.file_type(),
        Err(error) => return system(&error, given),
    };
    let removed = if kind.is_dir() {
        fs::remove_dir(path)
    } else {
        // A link to a folder is a folder to Windows.
        fs::remove_file(path).or_else(|error| if cfg!(windows) && kind.is_symlink() { fs::remove_dir(path) } else { Err(error) })
    };
    match removed {
        Ok(()) => done(),
        Err(error) => system(&error, given),
    }
}
