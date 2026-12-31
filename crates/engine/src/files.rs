//! The commands of files and libraries (`docs/commands.md`, 6.2): read, write, rename, delete, format and check.
//! A command that changes a file then checks the root, so that one call writes and checks.

use std::borrow::Cow;
use std::path::{Path, PathBuf};

use labcraft_check::case_key;
use serde_json::{Value, json};

use std::sync::Arc;

use crate::edits::{bytes_now, note, record, shared_bytes};
use crate::error::CommandError;
use crate::fmt::{Formatted, format_paths};
use crate::history::{Author, Change};
use crate::params::Params;
use crate::paths::{self, Place, Wanted};
use crate::registry::Command;
use crate::session::{Session, written};
use crate::walk::io_text;
use crate::workspace::{Kind, Read};

/// At most this much text in one `file.read` *(proposed)*, cut at the end of a line.
pub const MAX_READ: usize = 1 << 20;
/// At most this much text in one `file.write` *(proposed)*, whatever `--max-file-size`.
pub const MAX_WRITE: usize = 4 << 20;

pub(crate) fn is_simulation(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("toml"))
}

/// Whether the text reads as a simulation file: TOML whose keys at the top level each name a library that simulates
/// (`docs/commands.md`, section 2). An empty file is one. If not, why not, as the diagnostic of the tool would say it.
pub(crate) fn reads_as_simulation(session: &Session, text: &str) -> Result<(), String> {
    let simulating: Vec<&str> = session.config.natives.iter().filter(|library| library.simulates()).map(|library| library.name()).collect();
    let file = labcraft_runtime::simulation::read(text, session.config.limits.max_nesting()).map_err(|diagnostic| {
        let place = diagnostic.span.map(|span| format!(" (line {}, column {})", span.start.line, span.start.column)).unwrap_or_default();
        format!("{}{place}, {}", diagnostic.code, diagnostic.message)
    })?;
    match file.keys().into_iter().find(|key| !simulating.contains(key)) {
        Some(key) => Err(format!(
            "{}, `{}` names no library that simulates ({}){}",
            labcraft_runtime::simulation::NO_LIBRARY,
            labcraft_types::cut_text(key),
            simulating.join(", "),
            crate::error::did_you_mean(key, &simulating)
        )),
        None => Ok(()),
    }
}

pub(crate) fn not_simulation(parameter: &str, shown: &str, what: &str, why: &str) -> CommandError {
    CommandError::of(
        "file.not_simulation",
        parameter,
        format!(
            "`{shown}` {what} ({why}): a `.toml` file is reached only as a simulation file, TOML whose top-level keys each name a library that simulates"
        ),
    )
}

/// The bytes of a file of the project or of a shipped library, bounded by `--max-file-size`.
pub(crate) fn bytes_of(session: &Session, place: &Place, parameter: &str) -> Result<(Cow<'static, [u8]>, String), CommandError> {
    match place {
        Place::Shipped(shown) => {
            let bytes = session
                .config
                .shipped
                .file(shown)
                .ok_or_else(|| CommandError::of("path.not_found", parameter, format!("`{shown}` is no shipped file")))?;
            Ok((Cow::Borrowed(bytes), shown.clone()))
        }
        Place::Project { path, shown, exists } => {
            if !exists {
                return Err(CommandError::of("path.not_found", parameter, format!("`{shown}` does not exist")));
            }
            // A pipe or a device named `x.lcf` would block a read for ever: only a regular file is read.
            if session.ws.metadata(path).map(|metadata| metadata.kind).ok() != Some(Kind::File) {
                return Err(CommandError::of("path.invalid", parameter, format!("`{shown}` is not a regular file")));
            }
            let max = session.config.limits.max_file_size;
            match session.ws.read(path, max) {
                Ok(Read::Bytes(bytes)) if bytes.len() as u64 > max => Err(too_large(parameter, shown, bytes.len() as u64, max)),
                Ok(Read::Bytes(bytes)) => Ok((Cow::Owned(bytes), shown.clone())),
                Ok(Read::TooLarge(size)) => Err(too_large(parameter, shown, size, max)),
                Err(error) => Err(CommandError::of("file.unreadable", parameter, format!("`{shown}` cannot be read: {}", io_text(&error)))),
            }
        }
    }
}

fn too_large(parameter: &str, shown: &str, size: u64, max: u64) -> CommandError {
    CommandError::of("file.too_large", parameter, format!("`{shown}` holds {size} bytes, over the limit of {max} bytes"))
}

pub(crate) fn text_of(bytes: Cow<'static, [u8]>, parameter: &str, shown: &str) -> Result<String, CommandError> {
    String::from_utf8(bytes.into_owned()).map_err(|_| CommandError::of("file.unreadable", parameter, format!("`{shown}` is not UTF-8 text")))
}

/// The path of a file in the project, judged; a shipped file only to read.
fn project_file(session: &Session, params: &Params, parameter: &str, wanted: Wanted) -> Result<(PathBuf, String, bool), CommandError> {
    paths::in_project(&*session.ws, &session.root, params.text(parameter)?, parameter, wanted)
}

/// `file.read`.
pub fn read(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let place = paths::judge(&*session.ws, &session.root, params.text("path")?, "path", Wanted::File, true)?;
    let (bytes, shown) = bytes_of(session, &place, "path")?;
    let text = text_of(bytes, "path", &shown)?;
    if let Place::Project { path, .. } = &place
        && is_simulation(path)
        && let Err(why) = reads_as_simulation(session, &text)
    {
        return Err(not_simulation("path", &shown, "does not read as a simulation file", &why));
    }
    let from = params.u64("from").unwrap_or(1);
    let wanted = params.u64("lines");
    let lines_total = text.split_inclusive('\n').count() as u64;
    let mut out = String::new();
    // As JSON writes it: a control character takes six bytes there.
    let mut used = 0usize;
    let mut count: u64 = 0;
    let mut truncated = false;
    let first = usize::try_from(from.saturating_sub(1)).unwrap_or(usize::MAX);
    for line in text.split_inclusive('\n').skip(first) {
        if wanted.is_some_and(|wanted| count >= wanted) {
            break;
        }
        let cost: usize = line.chars().map(escaped_len).sum();
        if used + cost > MAX_READ {
            truncated = true;
            if count == 0 {
                // A line longer than the bound is cut, at the end of a character.
                for c in line.chars() {
                    used += escaped_len(c);
                    if used > MAX_READ {
                        break;
                    }
                    out.push(c);
                }
                count = 1;
            }
            break;
        }
        used += cost;
        out.push_str(line);
        count += 1;
    }
    Ok(json!({ "file": shown, "text": out, "from": from, "lines": count, "lines_total": lines_total, "truncated": truncated }))
}

/// What a character takes in a JSON string.
fn escaped_len(c: char) -> usize {
    match c {
        '"' | '\\' | '\n' | '\r' | '\t' | '\u{8}' | '\u{c}' => 2,
        c if u32::from(c) < 0x20 => 6,
        c => c.len_utf8(),
    }
}

/// Why the new file `shown` is refused beside `twin`.
pub(crate) fn case_twin(shown: &str, twin: &str) -> String {
    format!("`{shown}` differs from `{twin}` of the same folder only by its case or its spelling, which `check` refuses (`LC2024`)")
}

/// A name that differs from another of its folder only by its case or its spelling, which `check` refuses (`LC2024`).
pub(crate) fn refuse_case_twin(session: &Session, path: &Path, shown: &str, parameter: &str, except: Option<&Path>) -> Result<(), CommandError> {
    let (Some(folder), Some(name)) = (path.parent(), path.file_name()) else { return Ok(()) };
    let key = case_key(&name.to_string_lossy());
    let mut twin = None;
    let _ = session.ws.read_dir(folder, &mut |entry| {
        if let Ok(entry) = entry {
            let other = entry.name.to_string_lossy();
            let is_except = except.is_some_and(|except| except.file_name() == Some(entry.name.as_os_str()));
            if entry.name != name && !is_except && case_key(&other) == key && twin.is_none() {
                twin = Some(other.into_owned());
            }
        }
    });
    match twin {
        Some(twin) => Err(CommandError::of("path.invalid", parameter, case_twin(shown, &twin))),
        None => Ok(()),
    }
}

pub(crate) fn unwritable(parameter: &str, shown: &str, error: &std::io::Error) -> CommandError {
    CommandError::of("file.unwritable", parameter, format!("`{shown}` cannot be written: {}", io_text(error)))
}

/// After a change: the report of the root, or what was written.
fn then_check(session: &mut Session, check: bool, shown: &str) -> Result<Value, CommandError> {
    if check { session.root_check_document() } else { Ok(written(shown)) }
}

/// What a file holds before a command changes it, for the step of history (commands.md 9.1): `Some(None)` when it is
/// missing. `None` when the history cannot keep it: the session keeps none (the command line), or the file is over
/// `--max-file-size`, which a command may still replace or delete, with no step then (an `LC0006` file is fixed so).
fn before_of(session: &Session, path: &Path) -> Option<Option<Arc<[u8]>>> {
    if !session.keeps_history {
        return None;
    }
    bytes_now(session, path).ok().map(|bytes| bytes.map(|bytes| shared_bytes(session, path, bytes)))
}

/// The step of a command of files, when the history can keep what it changed and it changed something.
fn record_files(session: &mut Session, author: &Author, command: &Command, changes: Option<Vec<Change>>) {
    let Some(changes) = changes else { return };
    let changes: Vec<Change> = changes.into_iter().filter(|change| change.before != change.after).collect();
    record(session, author, command.label.to_owned(), changes);
}

/// `file.write`: a step of history (commands.md 9.1).
pub fn write(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    let (path, shown, exists) = project_file(session, params, "path", Wanted::File)?;
    let text = writable_text(session, params)?;
    if is_simulation(&path) {
        if exists {
            let (bytes, _) = bytes_of(session, &Place::Project { path: path.clone(), shown: shown.clone(), exists }, "path")?;
            if let Err(why) = reads_as_simulation(session, &String::from_utf8_lossy(&bytes)) {
                return Err(not_simulation("path", &shown, "exists and does not read as a simulation file, so it is not replaced", &why));
            }
        }
        if let Err(why) = reads_as_simulation(session, &text) {
            return Err(not_simulation("text", &shown, "would not read as a simulation file with this text", &why));
        }
    }
    write_text(session, author, command, path, &shown, exists, text)?;
    then_check(session, params.bool("check"), &shown)
}

/// The parameter `text` of a command that writes it: within [`MAX_WRITE`] and `--max-file-size`, CR LF made LF.
pub(crate) fn writable_text(session: &Session, params: &Params) -> Result<String, CommandError> {
    let text = params.text("text")?;
    let max = session.config.limits.max_file_size;
    if text.len() > MAX_WRITE || text.len() as u64 > max {
        let limit = (MAX_WRITE as u64).min(max);
        return Err(CommandError::of("file.too_large", "text", format!("the text holds {} bytes, over the limit of {limit} bytes", text.len())));
    }
    Ok(text.replace("\r\n", "\n"))
}

/// Writes the text of a file of the project, atomically, as one step of history (commands.md 9.1), with no check: the
/// text given, with the entries of `layout` of a rename that it makes (spec 11), which are the bytes it gives.
pub(crate) fn write_text(
    session: &mut Session,
    author: &Author,
    command: &Command,
    path: PathBuf,
    shown: &str,
    exists: bool,
    text: String,
) -> Result<Arc<[u8]>, CommandError> {
    let shown = shown.to_owned();
    if !exists {
        refuse_case_twin(session, &path, &shown, "path", None)?;
    }
    if exists && session.ws.metadata(&path).is_ok_and(|metadata| metadata.read_only) {
        return Err(CommandError::of("file.unwritable", "path", format!("`{shown}` is read-only")));
    }
    if let Some(folder) = path.parent() {
        session.ws.create_folders(folder).map_err(|error| unwritable("path", &shown, &error))?;
    }
    let before = before_of(session, &path);
    let old = match &before {
        Some(old) => old.clone(),
        None => bytes_now(session, &path).ok().flatten().map(Arc::from),
    };
    let bytes = text.into_bytes();
    let bytes = old.and_then(|old| followed(session, &path, &old, &bytes)).unwrap_or(bytes);
    session.forget();
    session.ws.write(&path, &bytes).map_err(|error| unwritable("path", &shown, &error))?;
    let after: Arc<[u8]> = Arc::from(bytes);
    note(session, &Change { path: path.clone(), shown: shown.clone(), before: None, after: Some(Arc::clone(&after)) }, false);
    let changes = before.map(|before| vec![Change { path, shown, before, after: Some(Arc::clone(&after)) }]);
    record_files(session, author, command, changes);
    Ok(after)
}

/// The bytes that replace `before` in a function file, with the entries of `layout` of each node they renamed moved to
/// its new name (spec 11, commands.md 9.1): `None` when they rename none, or the file is no function.
pub(crate) fn followed(session: &Session, path: &Path, before: &[u8], after: &[u8]) -> Option<Vec<u8>> {
    if !path.extension().is_some_and(|extension| extension == "lcf") {
        return None;
    }
    labcraft_edit::follow_renames(before, after, &session.config.limits).map(|followed| followed.bytes)
}

/// An existing file of the project that a command may change: a simulation file only if it reads as one.
fn existing_file(session: &Session, params: &Params, parameter: &str) -> Result<(PathBuf, String), CommandError> {
    let (path, shown) = paths::existing_in_project(&*session.ws, &session.root, params.text(parameter)?, parameter, Wanted::File)?;
    if session.ws.metadata(&path).map(|metadata| metadata.kind).ok() != Some(Kind::File) {
        return Err(CommandError::of("path.invalid", parameter, format!("`{shown}` is not a regular file")));
    }
    if is_simulation(&path) {
        let (bytes, _) = bytes_of(session, &Place::Project { path: path.clone(), shown: shown.clone(), exists: true }, parameter)?;
        if let Err(why) = reads_as_simulation(session, &String::from_utf8_lossy(&bytes)) {
            return Err(not_simulation(parameter, &shown, "does not read as a simulation file", &why));
        }
    }
    Ok((path, shown))
}

/// `file.rename`: a step of history, the file removed under its old name and made under the new one.
pub fn rename(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    let (from, from_shown) = existing_file(session, params, "from")?;
    let (to, to_shown, to_exists) = project_file(session, params, "to", Wanted::File)?;
    if is_simulation(&from) != is_simulation(&to) {
        return Err(CommandError::of("path.invalid", "to", "a simulation file stays a `.toml` file, and a program never becomes one"));
    }
    // The name as given: a change of case alone keeps the folder and changes the name.
    // The last name as given, when it names the judged file but for its case: `gain.lcf` for `Gain.lcf`.
    let given = params.text("to")?.replace('\\', "/");
    let given_name = given.split('/').rfind(|name| !name.is_empty() && *name != ".").unwrap_or_default().to_owned();
    let judged_name = to.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let target = match to.parent() {
        Some(folder) if case_key(&given_name) == case_key(&judged_name) => folder.join(&given_name),
        _ => to.clone(),
    };
    let same_file = to_exists && session.ws.canonicalize(&to).ok() == session.ws.canonicalize(&from).ok();
    if to_exists && !same_file {
        return Err(CommandError::of("path.invalid", "to", format!("`{to_shown}` exists already: delete it first, or choose another name")));
    }
    if target == from {
        return Err(CommandError::of("params.invalid", "to", "`to` names the file as it is already"));
    }
    refuse_case_twin(session, &target, &to_shown, "to", Some(&from))?;
    if let Some(folder) = target.parent() {
        session.ws.create_folders(folder).map_err(|error| unwritable("to", &to_shown, &error))?;
    }
    let bytes = before_of(session, &from);
    session.forget();
    session.ws.rename(&from, &target).map_err(|error| unwritable("from", &from_shown, &error))?;
    // The new name as given, which a change of case alone keeps.
    let last = target.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let target_shown = match to_shown.rsplit_once('/') {
        Some((folder, _)) => format!("{folder}/{last}"),
        None => last,
    };
    let moved = bytes.clone().flatten();
    note(session, &Change { path: from.clone(), shown: from_shown.clone(), before: None, after: None }, false);
    note(session, &Change { path: target.clone(), shown: target_shown.clone(), before: None, after: moved }, false);
    let changes = bytes.map(|bytes| {
        vec![
            Change { path: from, shown: from_shown, before: bytes.clone(), after: None },
            Change { path: target, shown: target_shown, before: None, after: bytes },
        ]
    });
    record_files(session, author, command, changes);
    session.root_check_document()
}

/// `file.delete`: a step of history, which undo reverses (architecture 12.8).
pub fn delete(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    let (path, shown) = existing_file(session, params, "path")?;
    // The list `private` of its library loses what the file declared, in the same step (commands.md 9.12).
    let list = crate::edits::private::deleted(session, &shown)?;
    let before = before_of(session, &path);
    session.forget();
    // The manifest first: it is given back when the file cannot be removed, and nothing is half done.
    let of_path = |error: CommandError| CommandError::of(error.code, "path", error.message);
    crate::edits::write_changes(session, list.as_slice(), false).map_err(of_path)?;
    if let Err(error) = session.ws.remove_file(&path) {
        crate::edits::write_changes(session, list.as_slice(), true).map_err(of_path)?;
        return Err(unwritable("path", &shown, &error));
    }
    note(session, &Change { path: path.clone(), shown: shown.clone(), before: None, after: None }, false);
    // The history cannot keep a file over the limit: what it can give back is the list.
    let file = before.map(|before| Change { path, shown, before, after: None });
    record_files(session, author, command, Some(file.into_iter().chain(list).collect()));
    session.root_check_document()
}

/// `file.format`: one step of history for the files it rewrote.
pub fn format(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    let (path, _) = paths::existing_in_project(&*session.ws, &session.root, params.text("path")?, "path", Wanted::FileOrFolder)?;
    let Formatted { mut report, files, changed, rewritten } =
        format_paths(&*session.ws, &[path], Some(&session.root), &session.config.limits, params.bool("check_only"), session.keeps_history);
    session.forget();
    let changes: Vec<Change> = rewritten
        .into_iter()
        .map(|(path, shown, before, after)| {
            let before = shared_bytes(session, &path, before);
            Change { path, shown, before: Some(before), after: Some(Arc::from(after.into_bytes())) }
        })
        .collect();
    for change in &changes {
        note(session, change, false);
    }
    record(session, author, command.label.to_owned(), changes);
    report.finish();
    serde_json::to_value(report.fmt_document(&files, changed))
        .map_err(|error| CommandError::internal(format!("the report does not write as JSON: {error}")))
}

/// `library.check`.
pub fn library_check(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let folder = params.str("folder").unwrap_or(".");
    let (path, _) = paths::existing_in_project(&*session.ws, &session.root, folder, "folder", Wanted::Folder)?;
    session.check_document(&path, params.bool("deny_warnings"))
}
