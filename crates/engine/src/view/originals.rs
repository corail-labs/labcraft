//! The libraries of other folders that the viewer shows, read only (ide.md 4, commands.md 9.12): each checked where it is, as a run of a
//! folder that uses it would check it, and again when something of it changed.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;

use labcraft_check::LINKED;

use super::{Opened, list_read_only, using_for};
use crate::drawings::{self, Loaded};
use crate::kept::{Seen, look_at_libraries_again};
use crate::linked::is_linked_file;
use crate::linked::reading::place_in;
use crate::paths;
use crate::session::Session;

/// A library as it was checked, and what tells later that it is still so: its files and those that it uses change.
pub(super) struct Original {
    from: LinkedFrom,
    seen: Seen,
    pub(super) loaded: Arc<Loaded>,
}

/// The folder whose `dependencies` give a library, and the text of its manifest, with an entry for that library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct LinkedFrom {
    pub(super) folder: PathBuf,
    pub(super) manifest: String,
}

/// What gives the library `library`, or the one above it: the folder open, else the root of the project. None when its check found no
/// such library.
pub(super) fn linked_from(session: &Session, library: &str) -> Option<LinkedFrom> {
    let (folder, checked) = match (&session.view.folder, &session.view.loaded) {
        (Some((folder, _)), Some(loaded)) => (folder, loaded.checked.as_ref()?),
        _ => (&session.root, session.kept_root().and_then(|kept| kept.checked.checked.first()).map(|(checked, _)| checked)?),
    };
    let name = library.split('.').next()?;
    let place = place_in(checked, name)?;
    let text = crate::walk::read_manifest(&*session.ws, folder, &session.config.limits, None).ok().flatten().unwrap_or_default();
    let (says, _) = labcraft_check::manifest::Manifest::read(text.trim_start_matches('\u{feff}')).ok()?;
    // One that only the manifest of another library names, or that of a folder below.
    let manifest = if says.dependencies.iter().any(|entry| entry.name == name) {
        text
    } else {
        crate::edits::dependencies::with_entry(&text, name, &paths::relative(folder, place)?).ok()?
    };
    Some(LinkedFrom { folder: folder.clone(), manifest })
}

/// Checks the library `library`, given by `from`; none when there is no such library there.
fn check_linked(session: &Session, library: &str, from: LinkedFrom) -> Option<Original> {
    let mut limits = session.config.limits.clone();
    limits.keep_per_file = labcraft_diagram::MAX_LINES;
    let seen = RefCell::new(Seen::default());
    let (checked, names) = using_for(session, library, true, &limits, Some(&from), Some(&seen))?;
    let folder = format!("{LINKED}{}", library.replace('.', "/"));
    let seen = seen.into_inner();
    let loaded = Arc::new(drawings::read_only_loaded(checked, names, &folder, seen.programs_in(&folder), &limits));
    Some(Original { from, seen, loaded })
}

/// [`super::open_shipped`], for a library of another folder: whether there is one of this name. One shown already is as the folder was read
/// last; with no folder open, nothing says that a file changed, and each call looks.
pub(super) fn open_linked(session: &mut Session, library: &str) -> bool {
    (session.view.folder.is_some() && session.view.linked.contains_key(library)) || open_linked_now(session, library)
}

/// [`open_linked`], as its files are now: what reads the text of one beside its check.
pub(super) fn open_linked_now(session: &mut Session, library: &str) -> bool {
    let from = linked_from(session, library);
    if let (Some(original), Some(from)) = (session.view.linked.get(library), &from)
        && is_current(session, original, from, &mut Seen::default())
    {
        return true;
    }
    if let Some(original) = session.view.linked.remove(library) {
        let is_of_it = |file: &str| {
            original.loaded.functions.iter().any(|function| function.shown == file) || original.loaded.type_files.iter().any(|of| of == file)
        };
        session.view.now.shipped.retain(|listed| !is_of_it(&listed.file));
        session.view.now.shipped_types.retain(|listed| !is_of_it(&listed.file));
    }
    let Some(original) = from.and_then(|from| check_linked(session, library, from)) else { return false };
    list_read_only(&mut session.view, library, &original.loaded);
    session.view.linked.insert(library.to_owned(), original);
    true
}

/// Whether what the check of a library read is so now. `seen` holds what was looked at already.
fn is_current(session: &Session, original: &Original, from: &LinkedFrom, seen: &mut Seen) -> bool {
    let config = &session.config;
    original.from == *from && {
        look_at_libraries_again(&*session.ws, &config.lib_paths, &original.seen, Some(&session.root), &config.limits, seen);
        original.seen.is_still_in(seen)
    }
}

/// The tabs of a library that is a copy now, and was a link, or the other way: its page, its types and its functions, which keep their names,
/// stay open. Once the folder was read again, and before what is gone closes.
pub(super) fn follow_moved(session: &mut Session) {
    let view = &session.view;
    let windows = std::iter::once(&view.main).chain(&view.detached).filter_map(|window| window.shown.tab());
    let tabs: Vec<Opened> = view.now.opened.iter().chain(&view.now.preview).cloned().chain(windows).collect();
    for tab in tabs {
        let now = &session.view.now;
        match &tab {
            Opened::Function(name) => {
                let listed = now.functions.iter().chain(&now.shipped).any(|listed| listed.function == *name);
                if let Some((library, _)) = name.rsplit_once('.').filter(|_| !listed) {
                    open_if_linked(session, library);
                }
            }
            Opened::Type(file) | Opened::Library(file) => {
                if now.tab_of_file(file).is_some() {
                    continue;
                }
                let to = file.strip_prefix(LINKED).map_or_else(|| format!("{LINKED}{file}"), str::to_owned);
                if let (Opened::Type(_), Some((folder, _))) = (&tab, to.strip_prefix(LINKED).and_then(|below| below.rsplit_once('/'))) {
                    open_if_linked(session, &folder.replace('/', "."));
                }
                if let Some(new) = session.view.now.tab_of_file(&to) {
                    session.view.tab_renamed(&tab, &new);
                }
            }
        }
    }
}

/// Opens the library `library` when it is one of `dependencies`, or under one.
fn open_if_linked(session: &mut Session, library: &str) {
    let first = library.split('.').next().unwrap_or_default();
    if session.view.now.linked.iter().any(|linked| linked.page.name == first && linked.place.is_some()) {
        open_linked(session, library);
    }
}

/// The libraries shown, once the folder was read again: those that a tab shows, or that Back and Forward lead to. The others go, and are
/// checked when one of theirs is asked for.
pub(super) fn read_linked_again(session: &mut Session) {
    let view = &session.view;
    if view.linked.is_empty() {
        return;
    }
    let tabs = view.now.opened.iter().cloned().chain(view.detached.iter().filter_map(|window| window.shown.tab())).chain(view.jumps.tabs().cloned());
    let tabs: BTreeSet<String> = tabs.map(|tab| tab.name().to_owned()).collect();
    let is_shown = |loaded: &Loaded| {
        loaded.functions.iter().any(|function| tabs.contains(&function.name)) || loaded.type_files.iter().any(|file| tabs.contains(file))
    };
    let shown: BTreeSet<String> = view.linked.iter().filter(|(_, original)| is_shown(&original.loaded)).map(|(library, _)| library.clone()).collect();
    let before = std::mem::take(&mut session.view.linked);
    let now = &mut session.view.now;
    now.shipped.retain(|listed| !is_linked_file(&listed.file));
    now.shipped_types.retain(|listed| !is_linked_file(&listed.file));
    // What several of them read is read once.
    let mut seen = Seen::default();
    for (library, original) in before.into_iter().filter(|(library, _)| shown.contains(library)) {
        let Some(from) = linked_from(session, &library) else { continue };
        let now = if is_current(session, &original, &from, &mut seen) { Some(original) } else { check_linked(session, &library, from) };
        if let Some(original) = now {
            list_read_only(&mut session.view, &library, &original.loaded);
            session.view.linked.insert(library, original);
        }
    }
}
