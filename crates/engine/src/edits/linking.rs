//! `library.add`, `library.copy_into_project`, `library.set_folder` and `library.unlink` (commands.md 6.7 and 9.12, spec 4.3): a library of
//! another folder is used by a link, or copied into the project. Nothing is ever written in its folder. What it uses, and what the
//! project would then say, comes from `check`, asked before anything is written: of the library alone, then of the project as it would be.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use labcraft_check::manifest::Manifest as Says;
use labcraft_check::{Checked, DeclaredLibrary, LINKED, PrimitiveLibrary, case_key};
use labcraft_format::is_name;
use labcraft_types::{Code, Diagnostic, Report, Severity, normalize};
use serde_json::{Value, json};

use super::compared::{Compared, MAX_COMPARED};
use super::library::{checked_of, said};
use super::manifest::{self, Manifest, quoted, with_key};
use super::{dependencies, folders, judge_revisions_of, result, texts};
use crate::error::{CommandError, Needs};
use crate::files::{is_simulation, reads_as_simulation};
use crate::history::{Author, Change, Folder, FolderChange, MAX_BYTES, bytes_of};
use crate::linked::reading::{is_never_used, linked_in};
use crate::params::Params;
use crate::paths;
use crate::registry::Command;
use crate::session::{Session, check_of};
use crate::walk::{self, BOUNDS, MANIFEST, io_text, slashed};
use crate::workspace::Read;

/// The most libraries copied by one command *(proposed)*: each is checked where it is, with all that it uses.
const MAX_COPIED: usize = 64;

/// The most files that a result names as left out of a copy *(proposed)*.
const MAX_LEFT_OUT: usize = 100;

/// The codes of an entry of `dependencies` that leads to no library.
const LEADS_NOWHERE: [Code; 2] = [Code::Lc0108, Code::Lc0109];

/// `library.add`.
pub(crate) fn add_library(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions_of(session, params, true)?;
    let folder = paths::folder_outside(&*session.ws, &session.root, params.text("from")?, "from")?;
    let (name, _) = name_of(session, &folder)?;
    let before = session.root_check_document()?;
    let manifest = joined_by(session, &name)?;
    if params.str("mode") == Some("copy") {
        let copies = Copies::gather(session, "from", vec![(name.clone(), folder)])?;
        let names = json!({ "library": name, "folder": name, "libraries": copies.names });
        return copies.write(session, author, command, &before, names);
    }
    link(session, author, command, manifest, (&name, &folder), dependencies::with_entry)
}

/// The manifest of the project, which a library of this name can join: one that the project or LabCraft has is refused.
fn joined_by(session: &Session, name: &str) -> Result<Manifest, CommandError> {
    if of_labcraft(session, name) {
        return Err(taken("from", format!("`{name}` is the name of a library of LabCraft, which this one would hide")));
    }
    let manifest = Manifest::about(session, ".", "from")?;
    if entries(&manifest)?.contains_key(name) {
        let message = format!(
            "`{name}` is in the `dependencies` of the project already: `Choose another folder` in its menu (`library.set_folder`) gives it another one"
        );
        return Err(taken("from", message));
    }
    Ok(manifest)
}

/// What `library.add` would do with a library, each mode judged as the command judges it, and nothing written: `{ "path" }` for a link,
/// `{ "folder", "libraries", "left_out" }` for a copy, or the `error` of the command. The check of the root was just made.
pub(super) fn would_add(session: &Session, name: &str, folder: &Path) -> (Value, Value) {
    let linked = || {
        let (path, _) = linked_by(session, joined_by(session, name)?, (name, folder), dependencies::with_entry)?;
        Ok(json!({ "path": path }))
    };
    let copied = || {
        joined_by(session, name)?;
        let copies = Copies::gather(session, "from", vec![(name.to_owned(), folder.to_path_buf())])?;
        let mut said = json!({ "folder": name, "libraries": copies.names });
        if let Some(said) = said.as_object_mut().filter(|_| !copies.left_out.is_empty()) {
            said.insert("left_out".to_owned(), json!(copies.left_out));
        }
        Ok(said)
    };
    let said = |judged: Result<Value, CommandError>| judged.unwrap_or_else(|error| error.to_json());
    (said(linked()), said(copied()))
}

/// `library.set_folder`.
pub(crate) fn set_folder(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions_of(session, params, true)?;
    let name = normalize(params.text("name")?).into_owned();
    let manifest = Manifest::about(session, ".", "name")?;
    known(&entries(&manifest)?, &name, "name")?;
    let folder = paths::folder_outside(&*session.ws, &session.root, params.text("from")?, "from")?;
    // A manifest that gives no name lets its folder bear any, as `check` does.
    if let Some(there) = says_of(session, &folder)?.name.filter(|there| normalize(there) != name) {
        let message = format!("the library there is `{}`, not `{name}`: `library.add` adds it", labcraft_edit::cut(&there));
        return Err(CommandError::of("params.invalid", "from", message));
    }
    session.root_check_document()?;
    link(session, author, command, manifest, (&name, &folder), dependencies::with_path)
}

/// `library.copy_into_project`.
pub(crate) fn copy_libraries(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions_of(session, params, true)?;
    let names: BTreeSet<String> = texts(params, "names")?.unwrap_or_default().iter().map(|name| normalize(name).into_owned()).collect();
    if names.is_empty() || names.len() > MAX_COPIED {
        return Err(CommandError::of("params.invalid", "names", format!("name the libraries to copy, at most {MAX_COPIED}")));
    }
    let entries = entries(&Manifest::about(session, ".", "names")?)?;
    for name in &names {
        known(&entries, name, "names")?;
    }
    let before = session.root_check_document()?;
    let mut start = Vec::new();
    for name in &names {
        let found = checked_of(session)?.and_then(|(checked, _)| place_of(checked, name));
        let Some(place) = found else {
            let message = format!("the library `{name}` is not where its entry says: `library.set_folder` gives its folder");
            return Err(CommandError::of("library.missing", "names", message));
        };
        start.push((name.clone(), place));
    }
    let copies = Copies::gather(session, "names", start)?;
    let names = json!({ "libraries": copies.names });
    copies.write(session, author, command, &before, names)
}

/// `library.unlink`: what uses the library is not changed, and `check` says which.
pub(crate) fn unlink(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions_of(session, params, true)?;
    let name = normalize(params.text("name")?).into_owned();
    let manifest = Manifest::about(session, ".", "name")?;
    known(&entries(&manifest)?, &name, "name")?;
    let text = dependencies::without_entries(manifest.text()?, &BTreeSet::from([name.as_str()])).map_err(|why| manifest.refused(&why))?;
    let change = manifest.becomes(session, text)?;
    manifest::finish_saying(session, author, command, change, said(json!({ "library": name })))
}

fn taken(parameter: &str, message: String) -> CommandError {
    CommandError::of("name.taken", parameter, message)
}

/// Whether LabCraft has a library of this name, its own or shipped with it.
pub(super) fn of_labcraft(session: &Session, name: &str) -> bool {
    PrimitiveLibrary::from_name(name).is_some() || session.config.shipped.find(name).is_some()
}

/// The entries of `dependencies` of the manifest of the project, by their names, each with its path when it has one.
fn entries(manifest: &Manifest) -> Result<BTreeMap<String, Option<String>>, CommandError> {
    let (says, _) = Says::read(manifest.text()?).map_err(|_| manifest.refused("is not TOML, and cannot be written"))?;
    Ok(says.dependencies.into_iter().map(|entry| (entry.name, entry.path.ok())).collect())
}

fn known(entries: &BTreeMap<String, Option<String>>, name: &str, parameter: &str) -> Result<(), CommandError> {
    if entries.contains_key(name) {
        return Ok(());
    }
    let message = format!("the `dependencies` of the manifest of the project have no `{}`", labcraft_edit::cut(name));
    Err(CommandError::of("params.invalid", parameter, message).expecting(&entries.keys().collect::<Vec<_>>()))
}

/// What the manifest of a folder outside the project says: nothing when it has none. A folder that holds no library is refused.
fn says_of(session: &Session, folder: &Path) -> Result<Says, CommandError> {
    let refused = |code, why: String| CommandError::of(code, "from", why);
    let alone = walk::walk_as(&*session.ws, folder, ".", &session.config.limits);
    if alone.reached().next().is_none() {
        return Err(refused("params.invalid", "the folder holds no library: no function, no type and no manifest directly in it".to_owned()));
    }
    let text = walk::read_manifest(&*session.ws, folder, &session.config.limits, None);
    let text = text.map_err(|why| refused("file.unreadable", format!("the manifest of the library cannot be read: {why}")))?;
    let Some(text) = text else { return Ok(Says::default()) };
    let read = Says::read(text.trim_start_matches('\u{feff}'));
    read.map(|(says, _)| says).map_err(|why| refused("file.unparsed", format!("the manifest of the library is not TOML: {why}")))
}

/// The name of a library outside the project, that of its manifest, else that of its folder, with what its manifest says.
pub(super) fn name_of(session: &Session, folder: &Path) -> Result<(String, Says), CommandError> {
    let of_folder = || folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
    let says = says_of(session, folder)?;
    let name = normalize(&says.name.clone().unwrap_or_else(of_folder)).into_owned();
    if is_name(&name) {
        return Ok((name, says));
    }
    let message = format!("`{}` is no name that a `use` can write: give the library a `name` in its manifest", labcraft_edit::cut(&name));
    Err(CommandError::of("name.invalid", "from", message))
}

/// The path that an entry of the project writes for this folder.
fn path_to(session: &Session, folder: &Path) -> Result<String, CommandError> {
    paths::relative(&session.root, folder).ok_or_else(|| {
        let message = "no relative path leads there from the project, as from another drive: the library can only be copied";
        CommandError::of("params.invalid", "from", message)
    })
}

/// A library, told apart from the others in a check: a folder of what is checked, one of `dependencies`, one of a `--lib-path`, or one
/// shipped with LabCraft; with its name.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Key {
    Ours(String),
    Linked(String),
    Path(String),
    Shipped(String),
}

impl Key {
    pub(super) fn of(library: &DeclaredLibrary) -> Key {
        if library.checked {
            Key::Ours(library.name.clone())
        } else if library.linked.is_some() {
            Key::Linked(library.called.clone())
        } else if library.shipped {
            Key::Shipped(library.name.clone())
        } else {
            Key::Path(library.name.clone())
        }
    }

    /// The name of the entry of `dependencies` that gives it.
    fn entry(&self) -> Option<&str> {
        match self {
            Key::Linked(name) => Some(first_of(name)),
            _ => None,
        }
    }

    fn shown(&self) -> String {
        match self {
            Key::Ours(name) if name.is_empty() => "the root of the project".to_owned(),
            Key::Ours(name) | Key::Linked(name) | Key::Path(name) | Key::Shipped(name) => format!("`{name}`"),
        }
    }
}

pub(super) fn first_of(name: &str) -> &str {
    name.split('.').next().unwrap_or(name)
}

/// The folder of the library of `dependencies` of this name, as a check found it.
fn place_of(checked: &Checked, name: &str) -> Option<PathBuf> {
    let found = checked.libraries.iter().find(|library| Key::of(library) == Key::Linked(name.to_owned()))?;
    Some(found.place.clone())
}

/// [`place_of`], for a library that an entry of the project gives.
fn entry_place(now: &Checked, name: &str) -> Option<PathBuf> {
    linked_in(now).find(|library| library.seen && library.called == name).map(|library| library.place.clone())
}

/// A library outside the project, checked where it is, alone: what it finds there is what its files mean.
struct Home {
    name: String,
    folder: PathBuf,
    checked: Checked,
    /// The project, when it is somewhere in the library, by its folders from it: no part of what is added.
    project: Option<String>,
}

impl Home {
    /// The check reads at most what `labcraft-cli check` does of that folder. An entry of it, or of a library that it brings, that leads
    /// nowhere is refused.
    fn of(session: &Session, name: &str, folder: &Path, parameter: &str) -> Result<Home, CommandError> {
        let config = &session.config;
        let mut limits = config.limits.clone();
        limits.max_report = MAX_COMPARED;
        let mut found = check_of(&*session.ws, &config.shipped, folder, folder, &config.lib_paths, &limits);
        // The project itself may be in the folder, and is no part of what is added: what its manifest says is not said of the library.
        let project = session.root.strip_prefix(folder).ok().map(slashed);
        let is_of_the_library = |diagnostic: &Diagnostic| {
            !project.as_deref().is_some_and(|project| diagnostic.file.strip_prefix(project).is_some_and(|rest| rest.starts_with('/')))
        };
        let said = |code: Code| found.report.diagnostics().iter().find(|diagnostic| diagnostic.code() == code && is_of_the_library(diagnostic));
        if let Some(over) = said(Code::Lc0010) {
            return Err(CommandError::of("params.invalid", parameter, format!("the library `{name}` is too large: {}", over.message)));
        }
        if let Some(nowhere) = LEADS_NOWHERE.into_iter().find_map(said) {
            let message = format!("`{}` of the library `{name}`: {}", nowhere.file, nowhere.message);
            return Err(CommandError::of("library.missing", parameter, message));
        }
        let Some((checked, _)) = found.checked.pop() else {
            return Err(CommandError::of("params.invalid", parameter, format!("the library `{name}` cannot be checked where it is")));
        };
        let project = project.map(|below| normalize(&below).replace('/', "."));
        Ok(Home { name: name.to_owned(), folder: folder.to_path_buf(), checked, project })
    }

    /// A library of the check at home by its name once it is a folder of the project: `None` for what is left out.
    fn in_the_project(&self, key: &Key) -> Option<Key> {
        match key {
            Key::Ours(name) => {
                let of_the_project = self.project.as_deref().is_some_and(|project| below(name, project));
                let whole = if name.is_empty() { self.name.clone() } else { format!("{}.{name}", self.name) };
                (!of_the_project).then_some(Key::Ours(whole))
            }
            other => Some(other.clone()),
        }
    }

    /// The names by which a `use` of the project finds the library and its sub-libraries.
    fn names_in_a_use(&self) -> impl Iterator<Item = String> + '_ {
        let keys = self.checked.libraries.iter().map(Key::of);
        keys.filter_map(|key| match self.in_the_project(&key)? {
            Key::Ours(name) => name.split('.').all(is_name).then_some(name),
            _ => None,
        })
    }
}

/// Whether the library `name` is that of `folder` or below it.
fn below(name: &str, folder: &str) -> bool {
    name.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// A `use` that would not find what it finds now.
struct Difference {
    holder: Key,
    called: String,
    /// What it would find.
    found: Option<Key>,
}

/// The libraries of the project as it would be, by their keys.
struct After<'c> {
    checked: &'c Checked,
    by_key: HashMap<Key, &'c DeclaredLibrary>,
    /// The folder of each copy, with that of its original.
    copied: Vec<(PathBuf, &'c Path)>,
}

impl<'c> After<'c> {
    fn of(compared: &'c Compared, copied: Vec<(PathBuf, &'c Path)>) -> Result<After<'c>, CommandError> {
        let Some((checked, _)) = compared.after.checked.first() else {
            return Err(CommandError::internal("the project after the command was not checked"));
        };
        Ok(After { checked, by_key: checked.libraries.iter().map(|library| (Key::of(library), library)).collect(), copied })
    }

    fn found(&self, library: &DeclaredLibrary, called: &str) -> Option<&'c DeclaredLibrary> {
        library.imports.get(called).and_then(|index| self.checked.libraries.get(*index as usize))
    }

    /// Whether a library is in this folder, or is the copy of one that is: the same files, whichever way a `use` finds them.
    fn is_from(&self, library: &DeclaredLibrary, folder: &Path) -> bool {
        let mut copied = self.copied.iter().filter_map(|(at, from)| Some(from.join(library.place.strip_prefix(at).ok()?)));
        !folder.as_os_str().is_empty() && (library.place == folder || copied.any(|from| from == folder))
    }

    /// What the libraries of `before` name that would mean something else, `moved` giving the key that each library would have: `None`
    /// for one left out.
    fn differences(&self, before: &Checked, moved: &dyn Fn(&Key) -> Option<Key>) -> Vec<Difference> {
        let mut differences = Vec::new();
        for library in &before.libraries {
            let Some(holder) = moved(&Key::of(library)) else { continue };
            let Some(now) = self.by_key.get(&holder) else { continue };
            for (called, target) in &library.imports {
                let Some(target) = before.libraries.get(*target as usize) else { continue };
                let Some(wanted) = moved(&Key::of(target)) else { continue };
                let found = self.found(now, called);
                if !found.is_some_and(|found| Key::of(found) == wanted || self.is_from(found, &target.place)) {
                    differences.push(Difference { holder: holder.clone(), called: called.clone(), found: found.map(Key::of) });
                }
            }
            // A library of the language gives way to one of the user.
            let replaced = library.of_the_language.iter().filter_map(|called| Some((called, self.found(now, called)?)));
            differences.extend(replaced.map(|(called, found)| Difference {
                holder: holder.clone(),
                called: called.clone(),
                found: Some(Key::of(found)),
            }));
        }
        differences.sort_by(|a, b| (&a.holder, &a.called).cmp(&(&b.holder, &b.called)));
        differences
    }

    /// A `use` of a library added that found nothing where it is, and finds nothing in the project either: its file there, and the name.
    fn lacking(&self, home: &Home, moved: &dyn Fn(&Key) -> Option<Key>) -> Option<(String, String)> {
        home.checked.libraries.iter().find_map(|library| {
            let now = self.by_key.get(&moved(&Key::of(library))?)?;
            library.missing.iter().find(|(_, name)| !now.imports.contains_key(name)).cloned()
        })
    }

    /// Refuses a library whose files would not find what they use, or would find something else.
    fn judge_home(
        &self,
        session: &Session,
        home: &Home,
        moved: &dyn Fn(&Key) -> Option<Key>,
        parameter: &str,
        linked: bool,
    ) -> Result<(), CommandError> {
        if let Some((file, name)) = self.lacking(home, moved) {
            return Err(self.missing(session, home, (&format!("`{file}`"), &name), parameter, linked));
        }
        match self.differences(&home.checked, moved).into_iter().next() {
            None => Ok(()),
            Some(Difference { holder, called, found: None }) => {
                let of_it = holder.shown() == format!("`{}`", home.name);
                let who = if of_it { "a file".to_owned() } else { format!("a file of {}", holder.shown()) };
                Err(self.missing(session, home, (&who, &called), parameter, linked))
            }
            Some(Difference { holder, called, found: Some(found) }) => {
                let message = format!("`use {called}` of the library {} would find another one in this project, {}", holder.shown(), found.shown());
                Err(taken(parameter, message))
            }
        }
    }

    /// `library.missing`, with what to do when the library looked for is at hand.
    fn missing(&self, session: &Session, home: &Home, (who, name): (&str, &str), parameter: &str, linked: bool) -> CommandError {
        let first = first_of(name);
        let here = |key: &Key| matches!(key, Key::Ours(ours) if first_of(ours) == first);
        let hint = if linked && self.by_key.keys().any(here) {
            format!(": the folder `{first}` of the project is not seen from a link, so copy `{}` instead", home.name)
        } else if let Some(place) = nearby(session, &home.folder, first) {
            format!(": add `{place}` first")
        } else {
            String::new()
        };
        let message = format!("{who} of `{}` uses the library `{}`, which it does not find here{hint}", home.name, labcraft_edit::cut(name));
        CommandError::of("library.missing", parameter, message)
    }
}

/// Where a library that a folder outside the project uses may be: a folder of its own, which it names as the root of a project does, a folder
/// above it, or beside one of those. Its path from the project.
fn nearby(session: &Session, folder: &Path, name: &str) -> Option<String> {
    // A folder above may hold the library without a name of its own in a manifest, and is then named as the folder is.
    let bears = |folder: &Path| {
        let named = folder.file_name().is_some_and(|own| normalize(&own.to_string_lossy()) == name);
        says_of(session, folder).is_ok_and(|says| says.name.map_or(named, |own| normalize(&own) == name))
    };
    let above = folder.ancestors().skip(1).take(8).flat_map(|above| [above.to_path_buf(), above.join(name)]);
    let found = std::iter::once(folder.join(name)).chain(above).find(|place| bears(place))?;
    paths::relative(&session.root, &found)
}

/// Writes an entry of `dependencies`, added or given another path by `write`, once the project that would have it is judged.
fn link(
    session: &mut Session,
    author: &Author,
    command: &Command,
    manifest: Manifest,
    (name, folder): (&str, &Path),
    write: fn(&str, &str, &str) -> Result<String, String>,
) -> Result<Value, CommandError> {
    let (path, change) = linked_by(session, manifest, (name, folder), write)?;
    manifest::finish_saying(session, author, command, change, said(json!({ "library": name, "path": path })))
}

/// The path that the entry of a library would have, and the change of the manifest, judged.
fn linked_by(
    session: &Session,
    manifest: Manifest,
    (name, folder): (&str, &Path),
    write: fn(&str, &str, &str) -> Result<String, String>,
) -> Result<(String, Option<Change>), CommandError> {
    let path = path_to(session, folder)?;
    let text = write(manifest.text()?, name, &path).map_err(|why| manifest.refused(&why))?;
    let change = manifest.becomes(session, text)?;
    if let Some(change) = &change {
        judge_link(session, &Home::of(session, name, folder, "from")?, change)?;
    }
    Ok((path, change))
}

/// Refuses a link that leads to no library, whose name is taken, or that lacks a library that it uses.
fn judge_link(session: &Session, home: &Home, change: &Change) -> Result<(), CommandError> {
    let probe = probe(session, home);
    let compared = Compared::of(session, &[change.clone(), probe.clone()])?;
    let after = After::of(&compared, Vec::new())?;
    let mut new = compared.new_ones(session, |_| None)?;
    new.retain(|diagnostic| diagnostic.file != probe.shown);
    if let Some(two) = new.iter().find(|diagnostic| diagnostic.code() == Code::Lc2026) {
        return Err(taken("from", format!("in `{}`, {}", two.file, two.message)));
    }
    if place_of(after.checked, &home.name).as_ref() != Some(&home.folder) {
        let said = compared.after.report.diagnostics().iter().find(|found| found.file == change.shown && found.severity() == Severity::Error);
        let why = said.map_or_else(String::new, |found| format!(": {}", found.message));
        return Err(CommandError::of("params.invalid", "from", format!("the project would not find `{}` there{why}", home.name)));
    }
    if let Some((now, _)) = checked_of(session)? {
        // What finds nothing any more is said by the diagnostics: a library given another folder may have lost some of what it held.
        let other = after.differences(now, &|key| Some(key.clone())).into_iter().find(|difference| difference.found.is_some());
        if let Some(Difference { holder, called, .. }) = other {
            let message = format!("`use {called}` of {} finds another library now, which `{}` would hide", holder.shown(), home.name);
            return Err(taken("from", message));
        }
    }
    let moved = |key: &Key| match home.in_the_project(key)? {
        Key::Ours(name) => Some(Key::Linked(name)),
        key => Some(key),
    };
    after.judge_home(session, home, &moved, "from", true)?;
    refuse_new(&new, "from", false)
}

/// The errors of a library that is missing, or of what a check leaves out, that the project would have and does not have now. In the files
/// of the project itself, only `of_the_project`.
fn refuse_new(new: &[&Diagnostic], parameter: &str, of_the_project: bool) -> Result<(), CommandError> {
    for diagnostic in new {
        let message = format!("in `{}`, {}", diagnostic.file, diagnostic.message);
        let counts = of_the_project || diagnostic.file.starts_with(LINKED);
        match diagnostic.code() {
            Code::Lc2004 | Code::Lc0108 | Code::Lc0109 if counts => return Err(CommandError::of("library.missing", parameter, message)),
            Code::Lc0010 => return Err(CommandError::of("params.invalid", parameter, message)),
            _ => {}
        }
    }
    Ok(())
}

/// A file that only the check of a link sees, and that is never written: it uses the library and each of its sub-libraries, which `check`
/// reads only once a `use` names them.
fn probe(session: &Session, home: &Home) -> Change {
    let mut stem = "labcraft_probe".to_owned();
    let path = loop {
        let path = session.root.join(format!("{stem}.lcf"));
        if session.ws.link_metadata(&path).is_err() {
            break path;
        }
        stem.push('_');
    };
    let mut text = "labcraft 1\n\n".to_owned();
    let end = format!("\nfn {stem}() -> () {{}}\n");
    let most = usize::try_from(session.config.limits.max_file_size).unwrap_or(usize::MAX);
    for name in home.names_in_a_use() {
        if text.len() + name.len() + end.len() + 8 > most {
            break;
        }
        text.push_str(&format!("use {name}\n"));
    }
    text.push_str(&end);
    Change { path, shown: format!("{stem}.lcf"), before: None, after: Some(Arc::from(text.into_bytes())) }
}

/// A file to copy, by its path from the folder of its library.
struct Copying {
    relative: PathBuf,
    shown: String,
    bytes: Arc<[u8]>,
}

/// A library to copy: what it is where it is, and its files.
struct Copied {
    home: Home,
    files: Vec<Copying>,
    /// The `.toml` files that do not read as simulation files, by their paths from the project: one with a mistake is among them.
    left_out: Vec<String>,
}

/// What a command that copies does, once it is judged.
struct Copies {
    names: Vec<String>,
    made: Vec<Folder>,
    changes: Vec<Change>,
    left_out: Vec<String>,
}

impl Copies {
    /// The libraries of `pending` with those of other folders that they use, and the project as it would be with them, judged.
    fn gather(session: &Session, parameter: &'static str, mut pending: Vec<(String, PathBuf)>) -> Result<Copies, CommandError> {
        let mut copying = Together { libraries: BTreeMap::new(), parameter };
        let root = names_at_the_root(session, parameter)?;
        let now = checked_of(session)?.map(|(now, _)| now);
        let mut left = MAX_BYTES as u64;
        loop {
            while let Some((name, folder)) = pending.pop() {
                if let Some(known) = copying.libraries.get(&name) {
                    if known.home.folder != folder {
                        return Err(taken(parameter, format!("two libraries to copy, of two folders, have the name `{name}`")));
                    }
                    continue;
                }
                if copying.libraries.len() >= MAX_COPIED {
                    let message = format!("the copy would bring more than {MAX_COPIED} libraries");
                    return Err(CommandError::of("params.invalid", parameter, message));
                }
                refuse_copy(session, &name, &folder, &root, parameter)?;
                if let Some(twin) = copying.libraries.keys().find(|other| case_key(other) == case_key(&name)) {
                    let message =
                        format!("the copy would bring `{twin}` and `{name}`, which differ only by their case: one folder on Windows and macOS");
                    return Err(taken(parameter, message));
                }
                let (files, left_out) = files_of(session, (&name, &folder), parameter, &mut left)?;
                let home = Home::of(session, &name, &folder, parameter)?;
                pending.extend(linked_in(&home.checked).map(|library| (library.called.clone(), library.place.clone())));
                // What it lacks and finds by an entry of the project is of another folder too: it comes along.
                let lacks = home.checked.libraries.iter().flat_map(|library| &library.missing).map(|(_, name)| first_of(name));
                let given = now.into_iter().flat_map(|now| lacks.clone().filter_map(|name| Some((name.to_owned(), entry_place(now, name)?))));
                pending.extend(given);
                copying.libraries.insert(name, Copied { home, files, left_out });
            }
            let (made, changes) = copying.work_out(session)?;
            let compared = Compared::of(session, &changes)?;
            let folders = copying.libraries.iter().map(|(name, copied)| (session.root.join(name), copied.home.folder.as_path()));
            let after = After::of(&compared, folders.collect())?;
            // The same, for what it does not lack where it is.
            let ours = |library: &&DeclaredLibrary| library.checked && copying.holds(&library.name);
            let found = after.checked.libraries.iter().filter(ours);
            let found = found.flat_map(|library| library.imports.keys().filter_map(|called| after.found(library, called)));
            let brought: BTreeSet<String> =
                found.filter_map(|found| Key::of(found).entry().map(str::to_owned)).filter(|name| !copying.holds(name)).collect();
            pending.extend(brought.into_iter().filter_map(|name| Some((name.clone(), place_of(after.checked, &name)?))));
            if pending.is_empty() {
                copying.judge(session, &compared, &after)?;
                let mut left_out: Vec<String> = copying.libraries.values_mut().flat_map(|copied| std::mem::take(&mut copied.left_out)).collect();
                left_out.truncate(MAX_LEFT_OUT);
                return Ok(Copies { names: copying.libraries.into_keys().collect(), made, changes, left_out });
            }
        }
    }

    fn write(self, session: &mut Session, author: &Author, command: &Command, before: &Value, names: Value) -> Result<Value, CommandError> {
        let step = folders::write_step(session, author, command.label, Some(FolderChange::Made(self.made)), self.changes.clone())?;
        let mut extra = said(names);
        if !self.left_out.is_empty() {
            extra.insert("left_out".to_owned(), json!(self.left_out));
        }
        result(session, step, &self.changes, false, before, extra)
    }
}

/// The libraries that one command copies, by their names.
struct Together {
    libraries: BTreeMap<String, Copied>,
    parameter: &'static str,
}

impl Together {
    /// Whether a library is one of them, or below one.
    fn holds(&self, name: &str) -> bool {
        self.libraries.contains_key(first_of(name))
    }

    /// The folders and the changes of the step: the files of the copies, then the manifests of the project, without the entries of what is
    /// copied.
    fn work_out(&self, session: &Session) -> Result<(Vec<Folder>, Vec<Change>), CommandError> {
        let (mut changes, mut made) = (Vec::new(), BTreeMap::new());
        for (name, copied) in &self.libraries {
            let root = session.root.join(name);
            for file in &copied.files {
                let (path, shown) = (root.join(&file.relative), format!("{name}/{}", file.shown));
                for folder in path.ancestors().skip(1).take_while(|folder| *folder != session.root) {
                    if made.contains_key(folder) {
                        break;
                    }
                    made.insert(folder.to_path_buf(), folder.strip_prefix(&session.root).map(slashed).unwrap_or_default());
                }
                let after = if file.relative.file_name().is_some_and(|name| name == MANIFEST) {
                    self.manifest_of(session, &path, copied, file)?
                } else {
                    Some(Arc::clone(&file.bytes))
                };
                changes.extend(after.map(|after| Change { path, shown, before: None, after: Some(after) }));
            }
        }
        changes.extend(self.manifests_of_the_project(session)?);
        if bytes_of(&changes) > MAX_BYTES {
            return Err(too_many_bytes(self.parameter));
        }
        Ok((made.into_iter().map(|(path, shown)| Folder { path, shown }).collect(), changes))
    }

    /// The entries of the manifest of `folder` that lead to a library copied. One of that name that leads elsewhere stays, and `check` says
    /// that one name is then two libraries.
    fn copied_entries<'e>(&self, session: &Session, folder: &Path, says: &'e Says) -> BTreeSet<&'e str> {
        let leads_to = |path: &String| crate::folders::linked_folder(&*session.ws, folder, path, Some(&session.root)).ok();
        let is_copied = |name: &str, path: Option<&String>| {
            self.libraries.get(name).is_some_and(|copied| path.and_then(leads_to).as_ref() == Some(&copied.home.folder))
        };
        let entries = says.dependencies.iter().filter(|entry| is_copied(&entry.name, entry.path.as_ref().ok()));
        entries.map(|entry| entry.name.as_str()).collect()
    }

    /// A manifest of a copy, `None` when nothing is left in it: without the entries of the libraries copied with it, and, for that of the
    /// library itself, with where it comes from (spec 4.2).
    fn manifest_of(&self, session: &Session, path: &Path, copied: &Copied, file: &Copying) -> Result<Option<Arc<[u8]>>, CommandError> {
        // Its errors name the original, which is the one to mend.
        let original = copied.home.folder.join(&file.relative);
        let shown = paths::relative(&session.root, &original).unwrap_or_else(|| file.shown.clone());
        let manifest = Manifest::read(path.to_path_buf(), shown, file.bytes.to_vec(), self.parameter);
        let mut text = manifest.text()?.to_owned();
        let (says, _) = Says::read(&text).map_err(|_| manifest.refused("is not TOML, and cannot be copied"))?;
        let mut gone = self.copied_entries(session, original.parent().unwrap_or(&copied.home.folder), &says);
        // Those that no `use` reads (spec 4.3) would lead elsewhere from the copy.
        gone.extend(says.dependencies.iter().map(|entry| entry.name.as_str()).filter(|name| is_never_used(name)));
        if !gone.is_empty() {
            text = dependencies::without_entries(&text, &gone).map_err(|why| manifest.refused(&why))?;
        }
        let library = (file.shown == MANIFEST).then_some(copied);
        if let (Some(copied), Some(folder)) = (library, path.parent()) {
            let path = paths::relative(folder, &copied.home.folder).map(|path| format!("path = {}", quoted(&path)));
            let version = says.version.map(|version| format!("version = {}", quoted(&version)));
            let from: Vec<String> = path.into_iter().chain(version).collect();
            let from = if from.is_empty() { "{}".to_owned() } else { format!("{{ {} }}", from.join(", ")) };
            text = with_key(&text, "copied_from", Some(&from)).map_err(|why| manifest.refused(&why))?;
        }
        let same = || Some(Arc::clone(&file.bytes));
        Ok(manifest.becomes(session, text)?.map_or_else(same, |change| change.after))
    }

    /// The manifests of the project that name a library copied, without its entry: the folder takes its place.
    fn manifests_of_the_project(&self, session: &Session) -> Result<Vec<Change>, CommandError> {
        let mut changes = Vec::new();
        for (folder, manifest) in Manifest::of_the_project(session, self.parameter) {
            let Ok((says, _)) = Says::read(manifest.text()?) else { continue };
            let gone = self.copied_entries(session, &folder, &says);
            if !gone.is_empty() {
                let text = dependencies::without_entries(manifest.text()?, &gone).map_err(|why| manifest.refused(&why))?;
                changes.extend(manifest.becomes(session, text)?);
            }
        }
        Ok(changes)
    }

    /// Refuses copies that the project could not use as it uses the links, or that would leave another library without one of them.
    fn judge(&self, session: &Session, compared: &Compared, after: &After<'_>) -> Result<(), CommandError> {
        let new = compared.new_ones(session, |file| self.holds(file.split('/').next()?).then(|| format!("{LINKED}{file}")))?;
        if let Some(two) = new.iter().find(|diagnostic| diagnostic.code() == Code::Lc2026) {
            return Err(self.two_of_a_name(session, format!("in `{}`, {}", two.file, two.message))?);
        }
        let moved = |key: &Key| match key {
            Key::Linked(name) if self.holds(name) => Some(Key::Ours(name.clone())),
            key => Some(key.clone()),
        };
        if let Some((now, _)) = checked_of(session)? {
            let own_name = now.libraries.iter().find_map(|library| library.own_name.as_deref());
            for Difference { holder, called, found } in after.differences(now, &moved) {
                match (&holder, found) {
                    (_, Some(found)) => {
                        let message = format!("`use {called}` of {} would find another library, {}", holder.shown(), found.shown());
                        return Err(taken(self.parameter, message));
                    }
                    (Key::Linked(_), None) => {
                        let message =
                            format!("the library {} uses `{called}`, and does not see a folder of the project: copy it too", holder.shown());
                        return Err(self.two_of_a_name(session, message)?);
                    }
                    (Key::Ours(_), None) => {
                        let Some(name) = own_name else { continue };
                        let message = format!(
                            "the project has a name, `{name}`: a folder of it is `{name}.{called}`, and its files write `use {called}`, which they would \
                             no longer find"
                        );
                        return Err(CommandError::of("params.invalid", self.parameter, message));
                    }
                    _ => {}
                }
            }
        }
        for copied in self.libraries.values() {
            let in_the_project = |key: &Key| copied.home.in_the_project(key).and_then(|key| moved(&key));
            after.judge_home(session, &copied.home, &in_the_project, self.parameter, false)?;
        }
        refuse_new(&new, self.parameter, true)
    }

    /// `name.taken`, since another library of `dependencies` uses one of those copied: `needs` gives the entries of the project to copy too.
    fn two_of_a_name(&self, session: &Session, message: String) -> Result<CommandError, CommandError> {
        let mut needs = Vec::new();
        if let Some((now, _)) = checked_of(session)? {
            let entries = entries(&Manifest::about(session, ".", self.parameter)?)?;
            let mut beside = BTreeMap::new();
            needs.extend(entries.into_keys().filter(|name| !self.holds(name) && self.is_brought_by(session, now, name, &mut beside)));
        }
        Ok(CommandError { needs: Some(Box::new(Needs { files: needs })), ..taken(self.parameter, message) })
    }

    /// Whether the entry `name` of the project brings one of them with it. `beside` keeps what each library uses of other folders, worked
    /// out once.
    fn is_brought_by(&self, session: &Session, now: &Checked, name: &str, beside: &mut BTreeMap<String, BTreeSet<String>>) -> bool {
        let (mut seen, mut pending) = (BTreeSet::new(), vec![name.to_owned()]);
        while let Some(name) = pending.pop() {
            if self.holds(&name) {
                return true;
            }
            if seen.insert(name.clone()) && (beside.len() < MAX_COPIED || beside.contains_key(&name)) {
                let used = beside.entry(name.clone()).or_insert_with(|| used_beside(session, now, &name));
                pending.extend(used.iter().cloned());
            }
        }
        false
    }
}

/// The libraries of other folders that one of them, `name`, uses or brings.
fn used_beside(session: &Session, now: &Checked, name: &str) -> BTreeSet<String> {
    let of_it = now.libraries.iter().filter(|library| library.linked.is_some() && first_of(&library.called) == name);
    let targets = of_it.flat_map(|library| library.imports.values()).filter_map(|index| now.libraries.get(*index as usize));
    let mut used: BTreeSet<String> = targets.filter_map(|target| Key::of(target).entry().map(str::to_owned)).collect();
    if let Some(home) = place_of(now, name).and_then(|place| Home::of(session, name, &place, "names").ok()) {
        used.extend(linked_in(&home.checked).map(|library| library.called.clone()));
    }
    used
}

/// What is directly in the project, by [`case_key`]: a copy takes the place of none of it, on any system.
fn names_at_the_root(session: &Session, parameter: &str) -> Result<HashSet<String>, CommandError> {
    let mut names = HashSet::new();
    let listed = session.ws.read_dir(&session.root, &mut |entry| {
        if let Ok(entry) = entry {
            names.insert(case_key(&normalize(&entry.name.to_string_lossy())));
        }
    });
    listed.map_err(|error| CommandError::of("file.unreadable", parameter, format!("the project cannot be read: {}", io_text(&error))))?;
    Ok(names)
}

/// Refuses a copy whose folder the project cannot have.
fn refuse_copy(session: &Session, name: &str, folder: &Path, root: &HashSet<String>, parameter: &str) -> Result<(), CommandError> {
    // A name that an entry of the project gives to it already takes the place of the library of LabCraft (spec 4.3).
    let linked = checked_of(session)?.is_some_and(|(now, _)| entry_place(now, name).is_some());
    if is_never_used(name) || !linked && of_labcraft(session, name) {
        return Err(taken(parameter, format!("the copy would bring `{name}`, which is the name of a library of LabCraft")));
    }
    if root.contains(&case_key(name)) {
        return Err(taken(parameter, format!("the project has a folder or a file `{name}` already, where the copy would go")));
    }
    if labcraft_check::kept_by_windows(name) {
        let message = format!("Windows keeps `{name}` for a device: no folder of the project can have this name (`LC2025`)");
        return Err(CommandError::of("path.invalid", parameter, message));
    }
    if session.root.starts_with(folder) {
        let message = format!("the library `{name}` holds the project itself: it can only be linked");
        return Err(CommandError::of("params.invalid", parameter, message));
    }
    Ok(())
}

fn too_many_bytes(parameter: &str) -> CommandError {
    let message = format!("the copy holds more than the {} MiB that undo can give back", MAX_BYTES >> 20);
    CommandError::of("file.too_large", parameter, message)
}

/// The files of a library and of its sub-libraries that a copy takes: its programs, its manifests and its simulation files, no hidden one and
/// no link; and the `.toml` files that are neither. `left` is what the command may still copy, in bytes.
fn files_of(session: &Session, (name, folder): (&str, &Path), parameter: &str, left: &mut u64) -> Result<(Vec<Copying>, Vec<String>), CommandError> {
    let (ws, limits) = (&*session.ws, &session.config.limits);
    let refused = |code, why: String| CommandError::of(code, parameter, format!("the library `{name}` cannot be copied: {why}"));
    let walked = walk::walk_within(ws, &[folder.to_path_buf()], Some(folder), limits, BOUNDS);
    let unread = |report: &Report| {
        let said = |code: Code| report.diagnostics().iter().find(|diagnostic| diagnostic.code() == code);
        let why = |found: &Diagnostic| format!("`{}`, {}", found.file, found.message);
        said(Code::Lc0010).map(|found| ("file.too_large", why(found))).or_else(|| said(Code::Lc0001).map(|found| ("file.unreadable", why(found))))
    };
    if walked.report.errors() > 0 {
        let (code, why) = unread(&walked.report).unwrap_or_else(|| ("file.unreadable", "a file of it cannot be read".to_owned()));
        return Err(refused(code, why));
    }
    let (tomls, more) = crate::simulations::toml_files(ws, folder, BOUNDS.files);
    if more {
        return Err(refused("file.too_large", format!("it holds more than {} files, or folders too deep", BOUNDS.files)));
    }
    let programs = walked.files.into_iter().map(|found| found.path);
    let mut paths: Vec<PathBuf> = programs.chain(walked.manifests.iter().map(|folder| folder.join(MANIFEST))).chain(tomls).collect();
    paths.sort();
    let (mut files, mut left_out) = (Vec::new(), Vec::new());
    let mut to_read = limits.max_library_size;
    // Each folder and file by its name without its case: no system must take two of them for one.
    let mut spelled: HashMap<String, String> = HashMap::new();
    for path in paths {
        let Ok(relative) = path.strip_prefix(folder) else { continue };
        let is_hidden = relative.components().any(|part| part.as_os_str().to_string_lossy().starts_with('.'));
        if is_hidden {
            continue;
        }
        let Some(shown) = relative.to_str().map(|text| slashed(Path::new(text))) else {
            return Err(refused("path.invalid", format!("the name of `{}` is not Unicode", slashed(relative))));
        };
        let is_manifest = relative.file_name().is_some_and(|name| name == MANIFEST);
        let of_toml = is_simulation(&path) && !is_manifest;
        let size = ws.metadata(&path).map_or(0, |metadata| metadata.len);
        // No simulation file is over the limit of a file.
        if of_toml && size > limits.max_file_size {
            left_out.push(format!("{name}/{shown}"));
            continue;
        }
        // What is read to know whether the copy takes it is bounded as a check is; what it takes, as the history.
        to_read = to_read.saturating_sub(size);
        if to_read == 0 || !of_toml && size > *left {
            return Err(too_many_bytes(parameter));
        }
        let bytes = match ws.read(&path, limits.max_file_size) {
            Ok(Read::Bytes(bytes)) if bytes.len() as u64 <= limits.max_file_size => bytes,
            Ok(_) if of_toml => {
                left_out.push(format!("{name}/{shown}"));
                continue;
            }
            Ok(_) => return Err(refused("file.too_large", format!("`{shown}` is over the limit of {} bytes", limits.max_file_size))),
            Err(error) => return Err(refused("file.unreadable", format!("`{shown}` cannot be read: {}", io_text(&error)))),
        };
        if of_toml && !std::str::from_utf8(&bytes).is_ok_and(|text| reads_as_simulation(session, text).is_ok()) {
            left_out.push(format!("{name}/{shown}"));
            continue;
        }
        *left = left.checked_sub(bytes.len() as u64).ok_or_else(|| too_many_bytes(parameter))?;
        paths::refuse_windows_forms(&shown, parameter)?;
        for (at, _) in shown.match_indices('/').chain([(shown.len(), "")]) {
            let part = shown.get(..at).unwrap_or(&shown);
            let twin = spelled.entry(case_key(&normalize(part))).or_insert_with(|| part.to_owned());
            if twin != part {
                return Err(refused("path.invalid", crate::files::case_twin(part, twin)));
            }
        }
        files.push(Copying { relative: relative.to_path_buf(), shown, bytes: Arc::from(bytes) });
    }
    // One without a manifest gets one, which says where the copy comes from.
    if !files.iter().any(|file| file.shown == MANIFEST) {
        files.push(Copying { relative: PathBuf::from(MANIFEST), shown: MANIFEST.to_owned(), bytes: Arc::from([]) });
    }
    Ok((files, left_out))
}
