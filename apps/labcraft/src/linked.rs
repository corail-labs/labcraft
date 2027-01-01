//! Following the folders of the libraries of other folders that a project uses (commands.md 9.12, "A change in an
//! original"; `docs/architecture.md`, 11.5), as [`crate::watch`] follows those of the project. The check says each before
//! it reads it ([`Follow`]), and which are left once it is done.
//!
//! Such a folder can go away, come back or give its place to another while the project is open, and the watch of a folder
//! does not see that: the folder that holds it is watched too, for its name alone, and every second each is looked for. One
//! whose files cannot be watched has them looked at every second, and the window says so.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use kit_i18n::{Said, says};
use labcraft_cli::setup::plain;
use labcraft_engine::linked::Follow;
use notify::event::ModifyKind;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};

use crate::session::Message;
use crate::watch::{EverySecond, Print, changes_a_drawing, fingerprint, hidden_below, watcher};

/// The folders followed, by their paths: what the session, the watchers and the look of every second share.
#[derive(Clone, Default)]
pub struct Followed(Arc<Mutex<BTreeMap<PathBuf, Folder>>>);

#[derive(Debug, Default)]
struct Folder {
    /// Whether the last check found it.
    there: bool,
    /// The folder that the disk had at this path when last looked at. One that the check refuses, behind a link, is a change once,
    /// not each second.
    seen: Option<Id>,
    /// It came, went or gave its place to another since it was watched: watched anew before it is read again.
    moved: bool,
    /// Why its files are not watched, as the window says it.
    refused: Option<Said>,
    /// Its files as last looked at, when they cannot be watched.
    prints: Option<Vec<Print>>,
}

/// What tells a folder from another put at its path: its place in the file system on Unix. Windows lets no one rename or remove a
/// folder above one that is watched, and the watch of the folder just above tells of the folder itself.
type Id = (u64, u64);

fn id(path: &Path) -> Option<Id> {
    std::fs::metadata(path).ok().filter(std::fs::Metadata::is_dir).map(|metadata| place(&metadata))
}

#[cfg(unix)]
fn place(metadata: &std::fs::Metadata) -> Id {
    use std::os::unix::fs::MetadataExt;
    (metadata.dev(), metadata.ino())
}

#[cfg(not(unix))]
fn place(_: &std::fs::Metadata) -> Id {
    (0, 1)
}

/// What the window says of a folder whose files are not watched.
fn unwatched(folder: &Path, error: &notify::Error) -> Said {
    says!("cannot watch `{folder}` ({error}): looking at its files every second", folder = plain(folder), error = error.to_string())
}

impl Folder {
    /// Whether its files are to be watched, rather than looked at or left.
    fn is_to_watch(&self) -> bool {
        self.there && self.refused.is_none()
    }
}

impl Followed {
    /// Never held while a watcher is asked something: it answers on the thread that calls the handlers, which wait for this.
    fn lock(&self) -> MutexGuard<'_, BTreeMap<PathBuf, Folder>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What the window says of the folders whose files are not watched.
    pub fn notices(&self) -> Vec<Said> {
        self.lock().values().filter_map(|folder| folder.refused.clone()).collect()
    }

    /// Whether the event changes what a check reads in one of them.
    fn holds_a_change(&self, event: &notify::Result<Event>) -> bool {
        let mut folders = self.lock();
        let event = match event {
            Ok(event) => event,
            // The system watches no more folders: a new sub-folder of one of them is not, and nothing tells of which. The next look
            // finds their files.
            Err(error) if matches!(error.kind, notify::ErrorKind::MaxFilesWatch) => {
                for (path, folder) in folders.iter_mut().filter(|(_, folder)| folder.is_to_watch()) {
                    (folder.refused, folder.prints) = (Some(unwatched(path, error)), Some(Vec::new()));
                }
                return false;
            }
            Err(_) => return false,
        };
        let read = |path: &PathBuf| folders.keys().any(|folder| path.starts_with(folder) && !hidden_below(folder, path));
        event.need_rescan() || event.paths.iter().any(|path| read(path) && changes_a_drawing(&event.kind, path))
    }

    /// Whether one of them came, went or gave its place to another.
    fn moves(&self, event: &notify::Result<Event>) -> bool {
        let Ok(event) = event else { return false };
        if !matches!(event.kind, EventKind::Create(_) | EventKind::Remove(_) | EventKind::Modify(ModifyKind::Name(_))) {
            return false;
        }
        let mut folders = self.lock();
        let mut moved = false;
        for path in &event.paths {
            if let Some(folder) = folders.get_mut(path) {
                folder.moved = true;
                moved = true;
            }
        }
        moved
    }

    /// One look at the disk: whether a folder came or went, or the files of one that is not watched changed.
    fn look(&self) -> bool {
        let followed: Vec<(PathBuf, bool)> = self.lock().iter().map(|(path, folder)| (path.clone(), folder.prints.is_some())).collect();
        let mut changed = false;
        for (path, prints) in followed {
            let now = id(&path);
            let prints = prints.then(|| fingerprint(std::slice::from_ref(&path)));
            let mut folders = self.lock();
            let Some(folder) = folders.get_mut(&path) else { continue };
            if folder.seen != now {
                folder.seen = now;
                folder.moved = true;
                changed = true;
            }
            if prints.is_some() && folder.prints.is_some() && folder.prints != prints {
                folder.prints = prints;
                changed = true;
            }
        }
        changed
    }
}

/// Follows the folders that the checks of a session name; dropping it stops it.
pub struct Following {
    /// The root of the project, whose own watch sees what is under it.
    project: PathBuf,
    followed: Followed,
    changes: Sender<Message>,
    /// None while the project uses no library of another folder.
    watchers: RefCell<Option<Watchers>>,
}

struct Watchers {
    /// Watches what each folder holds, or why the system gives no watch.
    within: notify::Result<RecommendedWatcher>,
    /// Watches the folders that hold them, each asked for once: one that Windows watches twice is never let go.
    above: Option<RecommendedWatcher>,
    parents: BTreeSet<PathBuf>,
    /// The folders that `within` watches, none inside another: on Linux, letting go of one lets go of all that it holds.
    outermost: BTreeSet<PathBuf>,
    /// Without it, what the watchers do not see waits for the next check.
    _look: Option<EverySecond>,
}

impl Watchers {
    fn new(followed: &Followed, changes: &Sender<Message>) -> Watchers {
        let watching = |changed: fn(&Followed, &notify::Result<Event>) -> bool| {
            let (followed, changes) = (followed.clone(), changes.clone());
            watcher(move |event| {
                if changed(&followed, &event) {
                    let _ = changes.send(Message::Changed);
                }
            })
        };
        let looked = followed.clone();
        Watchers {
            within: watching(Followed::holds_a_change),
            above: watching(Followed::moves).ok(),
            parents: BTreeSet::new(),
            outermost: BTreeSet::new(),
            _look: EverySecond::start(changes.clone(), move || looked.look()).ok(),
        }
    }

    /// Watches what `folder` holds, unless the watch of a folder around it does, or why not.
    fn watch(&mut self, folder: &Path) -> notify::Result<()> {
        if self.outermost.iter().any(|outer| folder.starts_with(outer)) {
            return Ok(());
        }
        let within = self.within.as_mut().map_err(|error| notify::Error::generic(&error.to_string()))?;
        let inside: Vec<PathBuf> = self.outermost.iter().filter(|inner| inner.starts_with(folder)).cloned().collect();
        for inner in &inside {
            let _ = within.unwatch(inner);
            self.outermost.remove(inner);
        }
        let watched = within.watch(folder, RecursiveMode::Recursive);
        if watched.is_err() {
            // On Linux, the sub-folders watched before the limit are still, and count in what the user has.
            let _ = within.unwatch(folder);
        }
        // Those inside are watched on their own again when the one around them cannot be.
        let now = if watched.is_ok() {
            vec![folder.to_path_buf()]
        } else {
            inside.into_iter().filter(|inner| within.watch(inner, RecursiveMode::Recursive).is_ok()).collect()
        };
        self.outermost.extend(now);
        watched
    }

    /// Watches the folder that holds `folder`; when it cannot be, the look of every second sees the same, later.
    fn watch_above(&mut self, folder: &Path) {
        if let (Some(parent), Some(above)) = (folder.parent(), &mut self.above)
            && self.parents.insert(parent.to_path_buf())
        {
            let _ = above.watch(parent, RecursiveMode::NonRecursive);
        }
    }

    /// Lets go of `folder`, and of the folder that holds it.
    fn forget(&mut self, folder: &Path) {
        // One that is gone is not watched any more, which is no error here.
        if let Ok(within) = &mut self.within
            && self.outermost.remove(folder)
        {
            let _ = within.unwatch(folder);
        }
        if let (Some(parent), Some(above)) = (folder.parent(), &mut self.above)
            && self.parents.remove(parent)
        {
            let _ = above.unwatch(parent);
        }
    }
}

impl Following {
    /// Sends [`Message::Changed`] to `changes` for each change of what a check reads in `followed`.
    pub fn new(project: &Path, followed: Followed, changes: Sender<Message>) -> Following {
        Following { project: project.to_path_buf(), followed, changes, watchers: RefCell::new(None) }
    }

    /// Watches what `path` holds, when it is to be watched, and the folder above it, where nothing does yet.
    fn cover(&self, watchers: &mut Watchers, path: &Path) {
        watchers.watch_above(path);
        if self.followed.lock().get(path).is_some_and(Folder::is_to_watch)
            && let Err(error) = watchers.watch(path)
        {
            let prints = fingerprint(&[path.to_path_buf()]);
            if let Some(folder) = self.followed.lock().get_mut(path) {
                (folder.refused, folder.prints) = (Some(unwatched(path, &error)), Some(prints));
            }
        }
    }
}

impl Follow for Following {
    fn reads(&self, folder: &Path, there: bool) {
        if folder.starts_with(&self.project) && !hidden_below(&self.project, folder) {
            return;
        }
        let mut folders = self.followed.lock();
        let known = folders.get(folder);
        if known.is_some_and(|known| known.there == there && !known.moved) {
            return;
        }
        let seen = match (there, id(folder)) {
            (true, now) => Some(now.unwrap_or_default()),
            (false, None) => None,
            // It came since the check looked, or the check refuses it: the next look says so once.
            (false, Some(_)) => known.and_then(|known| known.seen),
        };
        // The home folder or a whole disk is no library: neither watched nor looked at.
        let too_wide = if there { labcraft_cli::mcp::too_wide_folder(folder) } else { None };
        let refused = too_wide.map(|why| says!("not watching `{folder}`, {why}", folder = plain(folder), why = Said::message(why.to_string())));
        // Named before it is watched, so that the first event finds it.
        let known = folders.insert(folder.to_path_buf(), Folder { there, seen, refused, ..Folder::default() }).is_some();
        drop(folders);
        let mut watchers = self.watchers.borrow_mut();
        let watchers = watchers.get_or_insert_with(|| Watchers::new(&self.followed, &self.changes));
        if known {
            watchers.forget(folder);
        }
        self.cover(watchers, folder);
    }

    fn keeps(&self, folders: &BTreeSet<PathBuf>) {
        let mut followed = self.followed.lock();
        let gone: Vec<PathBuf> = followed.keys().filter(|folder| !folders.contains(*folder)).cloned().collect();
        followed.retain(|folder, _| folders.contains(folder));
        let left: Vec<PathBuf> = if gone.is_empty() { Vec::new() } else { followed.keys().cloned().collect() };
        drop(followed);
        let mut slot = self.watchers.borrow_mut();
        let Some(watchers) = slot.as_mut().filter(|_| !gone.is_empty()) else { return };
        if left.is_empty() {
            *slot = None;
            return;
        }
        for folder in gone {
            watchers.forget(&folder);
        }
        // Those that it was watched with.
        for folder in left {
            self.cover(watchers, &folder);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own for a test, removed with it.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Scratch {
            let folder = std::env::temp_dir().join(format!("labcraft-linked-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Scratch(folder)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_folder_that_goes_or_comes_is_one_change_even_when_the_check_refuses_it() {
        let folder = Scratch::new("comes");
        let meas = folder.0.join("meas");
        let followed = Followed::default();
        followed.lock().insert(meas.clone(), Folder::default());
        assert!(!followed.look(), "not there, as the check found it");
        std::fs::create_dir(&meas).unwrap();
        assert!(followed.look());
        assert!(followed.lock()[&meas].moved, "watched anew before it is read");
        // The check still does not find it, a link on the way: no change every second.
        assert!(!followed.look());
        std::fs::remove_dir(&meas).unwrap();
        assert!(followed.look());
        assert!(!followed.look());
    }

    #[test]
    fn the_files_of_a_folder_that_cannot_be_watched_are_looked_at() {
        let folder = Scratch::new("files");
        let followed = Followed::default();
        let prints = Some(fingerprint(std::slice::from_ref(&folder.0)));
        followed.lock().insert(folder.0.clone(), Folder { there: true, seen: id(&folder.0), prints, ..Folder::default() });
        std::fs::write(folder.0.join("results.log"), "1").unwrap();
        assert!(!followed.look());
        std::fs::create_dir(folder.0.join(".git")).unwrap();
        std::fs::write(folder.0.join(".git/HEAD"), "1").unwrap();
        assert!(!followed.look(), "no check reads a hidden folder");
        std::fs::write(folder.0.join("labcraft.toml"), "private = []\n").unwrap();
        assert!(followed.look());
        assert!(!followed.look());
    }

    /// Two libraries side by side: one that goes leaves the watch of the folder above to the other, and the last one ends all.
    #[test]
    fn the_folder_above_is_watched_once_for_all_it_holds() {
        let folder = Scratch::new("above");
        let (a, b) = (folder.0.join("a"), folder.0.join("b"));
        std::fs::create_dir(&a).unwrap();
        std::fs::create_dir(&b).unwrap();
        let (changes, _received) = std::sync::mpsc::channel();
        let following = Following::new(Path::new("/no/project"), Followed::default(), changes);
        assert!(following.watchers.borrow().is_none(), "nothing to watch yet");
        following.reads(&a, true);
        following.reads(&b, true);
        let above = || following.watchers.borrow().as_ref().map(|watchers| watchers.parents.clone());
        let only = Some(BTreeSet::from([folder.0.clone()]));
        assert_eq!(above(), only);
        following.keeps(&BTreeSet::from([b.clone()]));
        assert_eq!(above(), only);
        following.keeps(&BTreeSet::new());
        assert_eq!(above(), None);
    }

    /// A library inside another, each linked: the outer one is watched for both, and the inner one on its own once the outer is unlinked.
    #[test]
    fn a_folder_inside_another_is_still_watched_when_the_other_goes() {
        let folder = Scratch::new("inside");
        let (meas, raw) = (folder.0.join("meas"), folder.0.join("meas/raw"));
        std::fs::create_dir_all(&raw).unwrap();
        let (changes, _received) = std::sync::mpsc::channel();
        let following = Following::new(Path::new("/no/project"), Followed::default(), changes);
        let outermost = || following.watchers.borrow().as_ref().map(|watchers| watchers.outermost.clone()).unwrap_or_default();
        following.reads(&raw, true);
        following.reads(&meas, true);
        assert_eq!(outermost(), BTreeSet::from([meas.clone()]));
        following.keeps(&BTreeSet::from([raw.clone()]));
        assert_eq!(outermost(), BTreeSet::from([raw]));
    }

    #[test]
    fn a_system_that_watches_no_more_folders_has_their_files_looked_at() {
        let folder = Scratch::new("limit");
        std::fs::write(folder.0.join("f.lcf"), "labcraft 1\n").unwrap();
        let followed = Followed::default();
        followed.lock().insert(folder.0.clone(), Folder { there: true, seen: id(&folder.0), ..Folder::default() });
        assert!(!followed.holds_a_change(&Err(notify::Error::generic("another"))));
        assert!(followed.notices().is_empty());
        followed.holds_a_change(&Err(notify::Error::new(notify::ErrorKind::MaxFilesWatch)));
        assert!(followed.notices()[0].english().contains("looking at its files every second"), "{:?}", followed.notices());
        assert!(followed.look(), "what was missed is read");
        assert!(!followed.look());
    }

    /// Where the system tells them apart: on Windows, no folder above one that is watched can be renamed.
    #[cfg(unix)]
    #[test]
    fn another_folder_put_above_it_between_two_looks_is_a_change() {
        let folder = Scratch::new("swap");
        for bench in ["bench_a/meas", "next/meas"] {
            std::fs::create_dir_all(folder.0.join(bench)).unwrap();
        }
        let meas = folder.0.join("bench_a/meas");
        let followed = Followed::default();
        followed.lock().insert(meas.clone(), Folder { there: true, seen: id(&meas), ..Folder::default() });
        std::fs::rename(folder.0.join("bench_a"), folder.0.join("old")).unwrap();
        std::fs::rename(folder.0.join("next"), folder.0.join("bench_a")).unwrap();
        assert!(followed.look() && followed.lock()[&meas].moved);
    }
}
