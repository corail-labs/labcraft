//! Watching the folder and the folders of `--lib-path` (`docs/architecture.md`, 11.5): `notify` says when a program
//! file changes (`.lcf`, `.lct`, or a folder that holds them) or the manifest of a library (`labcraft.toml`), and the session checks again. A path that the system
//! refuses to watch (a limit of watches, a path that does not exist) is looked at every second, and the viewer says
//! so; the others are still watched. Symbolic links are not followed (`docs/cli.md`, section 1).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::time::{Duration, SystemTime};

use kit_i18n::{Said, says};
use notify::{Config, Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use labcraft_engine::walk::MANIFEST;

use crate::session::Message;

/// How often the files are looked at when they cannot be watched.
pub const POLL: Duration = Duration::from_secs(1);

/// A watch under way; dropping it stops it.
pub struct Watching {
    _watchers: Vec<RecommendedWatcher>,
    _look: Option<EverySecond>,
}

/// A look at the disk every second, on a thread of its own; dropping it stops it.
pub struct EverySecond(Arc<AtomicBool>);

impl Drop for EverySecond {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl EverySecond {
    /// Sends [`Message::Changed`] each time `look` says that something changed.
    pub fn start(changes: Sender<Message>, mut look: impl FnMut() -> bool + Send + 'static) -> std::io::Result<EverySecond> {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        std::thread::Builder::new().name("labcraft-poll".to_owned()).spawn(move || {
            while !flag.load(Ordering::Relaxed) {
                std::thread::sleep(POLL);
                if look() && changes.send(Message::Changed).is_err() {
                    return;
                }
            }
        })?;
        Ok(EverySecond(stop))
    }
}

/// A watcher that calls `handler`, and follows no symbolic link (`docs/cli.md`, section 1).
pub fn watcher(handler: impl FnMut(notify::Result<Event>) + Send + 'static) -> notify::Result<RecommendedWatcher> {
    RecommendedWatcher::new(handler, Config::default().with_follow_symlinks(false))
}

/// Whether a check reads this file: a program file, or the manifest of a library.
fn is_read(path: &Path) -> bool {
    let named = |name: &std::ffi::OsStr| name.eq_ignore_ascii_case(MANIFEST);
    let program = |extension: &std::ffi::OsStr| extension.eq_ignore_ascii_case("lcf") || extension.eq_ignore_ascii_case("lct");
    path.extension().is_some_and(program) || path.file_name().is_some_and(named)
}

/// Whether a change of this path can change a drawing: a file that a check reads, or a folder (it has no extension),
/// whose renaming or removal moves program files. A log that a bench writes in its folder changes nothing.
pub fn concerns(path: &Path) -> bool {
    path.extension().is_none() || is_read(path)
}

/// Whether `path` is under a hidden name below `watched`, which a walk never reads (`docs/cli.md`, section 1): the traces
/// that a run writes in `.labcraft/runs/` change no drawing.
pub fn hidden_below(watched: &Path, path: &Path) -> bool {
    path.strip_prefix(watched).is_ok_and(|below| below.components().any(|name| name.as_os_str().to_string_lossy().starts_with('.')))
}

/// Whether an event can change a drawing: a file that a check reads written, created, removed or renamed; a folder created,
/// removed or renamed, whatever its name (`v1.0`); a path that is gone, which may have been either.
pub fn changes_a_drawing(kind: &EventKind, path: &Path) -> bool {
    match kind {
        EventKind::Access(_) => false,
        EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(notify::event::ModifyKind::Name(_)) => {
            is_read(path) || path.is_dir() || !path.exists()
        }
        _ => is_read(path),
    }
}

/// Watches each of `paths`, sending [`Message::Changed`] for each change of a program file; the notice says which
/// paths are looked at every second instead, and why.
pub fn watch(paths: &[PathBuf], changes: Sender<Message>) -> (Watching, Option<Said>) {
    let mut watchers = Vec::new();
    let mut refused: Vec<(PathBuf, String)> = Vec::new();
    for path in paths {
        let sender = changes.clone();
        let watched = path.clone();
        let handler = move |event: notify::Result<Event>| {
            if let Ok(event) = event
                && event.paths.iter().any(|path| !hidden_below(&watched, path) && changes_a_drawing(&event.kind, path))
            {
                let _ = sender.send(Message::Changed);
            }
        };
        match watcher(handler) {
            Ok(mut watcher) => match watcher.watch(path, RecursiveMode::Recursive) {
                Ok(()) => watchers.push(watcher),
                Err(error) => refused.push((path.clone(), error.to_string())),
            },
            Err(error) => refused.push((path.clone(), error.to_string())),
        }
    }
    if refused.is_empty() {
        return (Watching { _watchers: watchers, _look: None }, None);
    }
    let said: Vec<String> = refused.iter().map(|(path, error)| format!("`{}` ({error})", path.display())).collect();
    let polled: Vec<PathBuf> = refused.into_iter().map(|(path, _)| path).collect();
    let mut before = fingerprint(&polled);
    let look = EverySecond::start(changes, move || {
        let now = fingerprint(&polled);
        let changed = now != before;
        before = now;
        changed
    });
    let notice = match &look {
        Ok(_) => says!("cannot watch {folders}: looking at its files every second", folders = said.join(", ")),
        Err(error) => says!("cannot watch {folders}, nor look at its files: {error}", folders = said.join(", "), error = error.to_string()),
    };
    (Watching { _watchers: watchers, _look: look.ok() }, Some(notice))
}

/// The path, size and time of a file.
pub type Print = (PathBuf, u64, Option<SystemTime>);

/// That of each file that a check reads under `paths`, without following links.
pub fn fingerprint(paths: &[PathBuf]) -> Vec<Print> {
    let mut found = Vec::new();
    for path in paths {
        collect(path, &mut found, 0);
    }
    found.sort();
    found
}

fn collect(path: &Path, found: &mut Vec<Print>, depth: usize) {
    // As deep as a walk goes (cli.md, section 1).
    if depth > 256 {
        return;
    }
    let Ok(metadata) = std::fs::symlink_metadata(path) else { return };
    if metadata.is_dir() {
        let Ok(entries) = std::fs::read_dir(path) else { return };
        for entry in entries.flatten() {
            // No check reads a hidden name, and `.git` holds many files.
            if !entry.file_name().to_string_lossy().starts_with('.') {
                collect(&entry.path(), found, depth + 1);
            }
        }
    } else if metadata.is_file() && concerns(path) {
        found.push((path.to_path_buf(), metadata.len(), metadata.modified().ok()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_renamed_counts_whatever_its_name_and_a_log_written_does_not() {
        use notify::event::{DataChange, ModifyKind, RenameMode};
        let renamed = EventKind::Modify(ModifyKind::Name(RenameMode::Any));
        let written = EventKind::Modify(ModifyKind::Data(DataChange::Any));
        let here = std::env::temp_dir();
        assert!(changes_a_drawing(&renamed, &here.join("labcraft-gone-v1.0")));
        assert!(changes_a_drawing(&renamed, &here));
        assert!(changes_a_drawing(&written, Path::new("a/main.lcf")));
        assert!(changes_a_drawing(&written, Path::new("a/labcraft.toml")), "the manifest of a library");
        assert!(!changes_a_drawing(&written, Path::new("a/bench.toml")), "a simulation file");
        assert!(!changes_a_drawing(&written, &here.join("results.log")));
        assert!(!changes_a_drawing(&EventKind::Access(notify::event::AccessKind::Any), Path::new("a/main.lcf")));
    }

    #[test]
    fn what_a_run_writes_under_a_hidden_name_is_no_change() {
        let watched = Path::new("/w/.config/bench");
        assert!(hidden_below(watched, Path::new("/w/.config/bench/.labcraft/runs/main.trace.jsonl.1-1-r1.partial")));
        assert!(hidden_below(watched, Path::new("/w/.config/bench/.git")));
        assert!(!hidden_below(watched, Path::new("/w/.config/bench/main.lcf")), "a hidden name above the folder counts not");
        assert!(!hidden_below(watched, Path::new("/w/.config/bench/drivers/open.lcf")));
    }

    #[test]
    fn only_program_files_and_folders_concern_a_drawing() {
        for path in ["a/main.lcf", "a/Verdict.LCT", "a/drivers"] {
            assert!(concerns(Path::new(path)), "{path}");
        }
        for path in ["a/results.log", "a/main.lcf.swp", "a/notes.md"] {
            assert!(!concerns(Path::new(path)), "{path}");
        }
    }
}
