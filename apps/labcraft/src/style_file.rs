//! The file of `--style` (`docs/cli.md`, 8; notation 10): the values of the notation that the viewer draws with, written
//! with the defaults when it does not exist yet, and read again each time it is saved. A file that cannot be read, or
//! whose values are refused, leaves the values before, and the viewer says why.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use kit_i18n::{Said, counts, says};
use labcraft_diagram::style::{self, Style};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::session::Message;

/// How many colours below notation 8 the notice names.
const NAMED: usize = 4;

/// Writes the defaults into `path` when nothing is there; says why it could not.
pub fn prepare(path: &Path) -> Result<(), Said> {
    match std::fs::symlink_metadata(path) {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => std::fs::write(path, style::file_of(&Style::default()))
            .map_err(|error| says!("cannot write the defaults into `{file}`: {error}", file = path.display(), error = error.to_string())),
        Err(error) => Err(says!("cannot read `{file}`: {error}", file = path.display(), error = error.to_string())),
    }
}

/// The values of the file, if it can be read and they are taken, and what the viewer says of them: why they were not
/// taken, or which colours fall below the contrasts of notation 8.
pub fn read(path: &Path) -> (Option<Style>, Option<Said>) {
    let text = match std::fs::metadata(path) {
        Ok(metadata) if metadata.len() > style::MAX_FILE as u64 => Err(says!("more than {limit} bytes", limit = style::MAX_FILE)),
        Ok(_) => std::fs::read(path)
            .map_err(|error| Said::as_it_is(error.to_string()))
            .and_then(|bytes| String::from_utf8(bytes).map_err(|_| says!("not UTF-8"))),
        Err(error) => Err(Said::as_it_is(error.to_string())),
    };
    let read = text.and_then(|text| style::read(&text).map_err(Said::message));
    match read {
        Err(problem) => (None, Some(says!("`{file}`: {problem}; the values before stay", file = path.display(), problem))),
        Ok(style) => {
            let problems = style::contrast_problems(&style);
            let named = problems.iter().take(NAMED).map(|problem| Said::message(problem.clone()));
            let notice = named.reduce(|first, next| says!("{first}; {next}", first, next)).map(|mut said| {
                if problems.len() > NAMED {
                    said = counts!(problems.len() - NAMED, "{said}; and {n} more", "{said}; and {n} more", said);
                }
                says!("`{file}`: colours below the contrasts of notation 8: {problems}", file = path.display(), problems = said)
            });
            (Some(style), notice)
        }
    }
}

/// Watches the folder of `path`, not its subfolders, and sends [`Message::StyleChanged`] when the file is written,
/// replaced or removed: an editor that saves by renaming a new file over it is seen too.
pub fn watch(path: &Path, changes: Sender<Message>) -> Result<RecommendedWatcher, Said> {
    let name = path.file_name().map(ToOwned::to_owned);
    let folder: PathBuf = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.to_path_buf(),
        _ => PathBuf::from("."),
    };
    let handler = move |event: notify::Result<Event>| {
        if let Ok(event) = event
            && !matches!(event.kind, EventKind::Access(_))
            && event.paths.iter().any(|changed| changed.file_name() == name.as_deref())
        {
            let _ = changes.send(Message::StyleChanged);
        }
    };
    let mut watcher = crate::watch::watcher(handler).map_err(|error| Said::as_it_is(error.to_string()))?;
    watcher
        .watch(&folder, RecursiveMode::NonRecursive)
        .map_err(|error| says!("cannot watch `{folder}`: {error}", folder = folder.display(), error = error.to_string()))?;
    Ok(watcher)
}
