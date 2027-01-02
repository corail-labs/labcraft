//! `library.create` and `library.rename` (commands.md 6.7, spec 4 and 4.2): a library is a folder with its manifest, and a rename follows its
//! name in every file of the project, in one step. What a name of a library means is asked of `check`, never worked out here.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use labcraft_check::manifest::Manifest as Says;
use labcraft_check::{Checked, CheckedFile, DeclaredLibrary, Meaning, PrimitiveLibrary};
use labcraft_edit::{Files, Imports, LibraryRename};
use labcraft_types::{Interner, normalize};
use serde_json::{Map, Value, json};

use super::folders::{self, Moved, write_step};
use super::manifest::{Manifest, has_key, quoted, with_key};
use super::{Texts, check_root_after, command_error, judge_revisions_of, programs_besides, result, shared_bytes};
use crate::error::CommandError;
use crate::history::{Author, Change, Folder, FolderChange};
use crate::params::Params;
use crate::paths::{self, Wanted};
use crate::registry::Command;
use crate::session::Session;
use crate::workspace::Workspace;

/// A library that a command makes: its folder, with those above it that are missing, and its manifest.
pub(super) struct NewLibrary {
    /// Its folder, as the disk writes the ones above it that are there.
    pub path: PathBuf,
    name: String,
    shown: String,
    /// The folders that are missing, the one above all first.
    pub folders: Vec<Folder>,
    pub manifest: Change,
}

/// `library.create`: a folder and its manifest.
pub(crate) fn create_library(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions_of(session, params, true)?;
    let made = new_library(session, params.text("path")?, "path", params.str("description"))?;
    let changes = vec![made.manifest];
    let before = session.root_check_document()?;
    let step = write_step(session, author, command.label, Some(FolderChange::Made(made.folders)), changes.clone())?;
    result(session, step, &changes, false, &before, named(&made.name, &made.shown))
}

/// The library that the folder `given` would be, which `parameter` names; nothing is written. Why it cannot be one: its folder is there,
/// its name is taken, or no `use` can write it.
pub(super) fn new_library(
    session: &mut Session,
    given: &str,
    parameter: &'static str,
    description: Option<&str>,
) -> Result<NewLibrary, CommandError> {
    let (path, shown, exists) = paths::in_project(&*session.ws, &session.root, given, parameter, Wanted::Folder)?;
    if exists {
        return Err(CommandError::of("path.exists", parameter, exists_already(&shown)));
    }
    // As the disk writes the folders that are there, whatever their case in `given`.
    let shown = path.strip_prefix(&session.root).map(crate::walk::slashed).unwrap_or(shown);
    let mut folders: Vec<Folder> = Vec::new();
    for missing in path.ancestors().take_while(|path| session.ws.link_metadata(path).is_err()) {
        let shown = missing.strip_prefix(&session.root).map(crate::walk::slashed).unwrap_or_default();
        folders.push(Folder { path: missing.to_path_buf(), shown });
    }
    folders.reverse();
    // A `use` names each folder on the way.
    for folder in shown.split('/') {
        labcraft_edit::library_name(&normalize(folder), parameter).map_err(command_error)?;
    }
    for folder in &folders {
        crate::files::refuse_case_twin(session, &folder.path, &folder.shown, parameter, None)?;
    }
    let name = normalize(shown.rsplit('/').next().unwrap_or_default()).into_owned();
    refuse_taken(session, &name, parameter)?;
    // A folder comes before a library of a `--lib-path` (cli.md 3): the files that use one of that name would lose it.
    let called = normalize(&shown).replace('/', ".");
    if checked_of(session)?
        .is_some_and(|(checked, _)| checked.libraries.iter().any(|library| library.checked && library.imports.contains_key(&called)))
    {
        let message = format!("a file of the project uses a library `{called}` of a `--lib-path`, which this one would hide: choose another name");
        return Err(CommandError::of("name.taken", parameter, message));
    }
    let mut text = format!("name = {}\nversion = \"0.1.0\"\n", quoted(&name));
    if let Some(description) = description {
        text.push_str(&format!("description = {}\n", quoted(description)));
    }
    if text.len() as u64 > session.config.limits.max_file_size {
        return Err(CommandError::of("file.too_large", "description", "the manifest would be over the limit of `--max-file-size`"));
    }
    let manifest = Folder { path: path.join(crate::walk::MANIFEST), shown: labcraft_check::manifest::shown(&shown) };
    let manifest = Change { path: manifest.path, shown: manifest.shown, before: None, after: Some(text.into_bytes().into()) };
    Ok(NewLibrary { path, name, shown, folders, manifest })
}

fn exists_already(folder: &str) -> String {
    format!("the folder `{folder}` exists already: choose another name")
}

fn of_labcraft(name: &str) -> String {
    format!("`{name}` is the name of a library of LabCraft: choose another name")
}

/// Why `library.create` would refuse the new folder `path` for its name alone, as it is typed: `files`, those of the project, their
/// folders taken; `shipped`, the libraries of LabCraft. The command judges it again, on the folders as they are then.
pub fn new_library_refused<'a>(path: &str, files: impl IntoIterator<Item = &'a str>, shipped: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let (above, own) = path.rsplit_once('/').unwrap_or(("", path));
    let name = normalize(own);
    if let Err(error) = labcraft_edit::library_name(&name, "path") {
        return Some(error.message);
    }
    if PrimitiveLibrary::from_name(&name).is_some() || shipped.into_iter().any(|library| library.split('.').next() == Some(&*name)) {
        return Some(of_labcraft(&name));
    }
    let key = labcraft_check::case_key(own);
    let mut twin = None;
    for file in files {
        // The folder of `file` that would be beside the new one.
        let under = if above.is_empty() { Some(file) } else { file.strip_prefix(above).and_then(|rest| rest.strip_prefix('/')) };
        let Some((beside, _)) = under.and_then(|rest| rest.split_once('/')) else { continue };
        if beside == own {
            return Some(exists_already(path));
        }
        if labcraft_check::case_key(beside) == key {
            twin = Some(crate::files::case_twin(path, beside));
        }
    }
    twin
}

/// `names` of the result: the library, and its folder after the step.
fn named(name: &str, folder: &str) -> Map<String, Value> {
    said(json!({ "library": name, "folder": folder }))
}

/// What the result of a command of a library says beside its files.
pub(super) fn said(names: Value) -> Map<String, Value> {
    let mut extra = Map::new();
    extra.insert("names".to_owned(), names);
    extra.insert("renamed".to_owned(), json!([]));
    extra
}

/// A name that a library of LabCraft has, or one of another folder that a manifest of the project names, is `name.taken`.
pub(super) fn refuse_taken(session: &mut Session, name: &str, parameter: &str) -> Result<(), CommandError> {
    let taken = |what: String| Err(CommandError::of("name.taken", parameter, format!("`{name}` is the name of {what}: choose another name")));
    if super::linking::of_labcraft(session, name) {
        return Err(CommandError::of("name.taken", parameter, of_labcraft(name)));
    }
    // The entries of every manifest of the project, those that lead nowhere too, and what the libraries of other folders bring.
    let root = session.root.clone();
    let walked = crate::walk::walk(&*session.ws, std::slice::from_ref(&root), Some(&root), &session.config.limits);
    for folder in walked.manifests {
        let read = crate::walk::read_manifest(&*session.ws, &folder, &session.config.limits, None).ok().flatten();
        let says = read.and_then(|text| Says::read(&text).ok());
        if says.is_some_and(|(says, _)| says.dependencies.iter().any(|entry| entry.name == name)) {
            let shown = labcraft_check::manifest::shown(&folder.strip_prefix(&root).map(crate::walk::slashed).unwrap_or_default());
            return taken(format!("a library of another folder, in the `dependencies` of `{shown}`"));
        }
    }
    session.checked(&root)?;
    let linked = |library: &DeclaredLibrary| library.linked.is_some() && library.called.split('.').next() == Some(name);
    if checked_of(session)?.is_some_and(|(checked, _)| checked.libraries.iter().any(linked)) {
        return taken("a library of another folder, which one of the project uses".to_owned());
    }
    Ok(())
}

pub(super) fn checked_of(session: &Session) -> Result<Option<(&Checked, &Interner)>, CommandError> {
    let kept = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
    Ok(kept.checked.checked.first().map(|(checked, names)| (checked, names)))
}

/// `library.rename`: the folder, the `name` of the manifest, and every name written with it in the project.
pub(crate) fn rename_library(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions_of(session, params, true)?;
    let (path, shown) = paths::existing_in_project(&*session.ws, &session.root, params.text("folder")?, "folder", Wanted::Folder)?;
    let is_root = shown == ".";
    let new = normalize(params.text("name")?).into_owned();
    labcraft_edit::library_name(&new, "name").map_err(command_error)?;
    refuse_taken(session, &new, "name")?;
    let root = session.root.clone();
    session.checked(&root)?;
    // The library as `check` names it, by its folders from the root; its own name for the root.
    let folder = if is_root { String::new() } else { normalize(&shown).replace('/', ".") };
    let found = checked_of(session)?.and_then(|(checked, _)| checked.libraries.iter().find(|library| library.checked && library.name == folder));
    let refused = |why: String| CommandError::of("params.invalid", "folder", why);
    if is_root && found.is_none_or(|library| library.own_name.is_none()) {
        return Err(refused(
            "the root has no manifest that gives it a `name` that a `use` can write: it is a project, and no library to rename".to_owned(),
        ));
    }
    if found.is_none() {
        return Err(refused(format!("the folder `{shown}` is no library: it holds no program and no manifest")));
    }
    // `check` names the folder `a.b` as it names `a/b`, and a `use a.b` means the second one alone.
    if shown.contains('.') && !is_root && session.ws.metadata(&session.root.join(shown.replace('.', "/"))).is_ok() {
        return Err(refused(format!(
            "the names of `{shown}` and of `{}` cannot be told apart in the files: rename the folder by itself",
            shown.replace('.', "/")
        )));
    }
    let moved = if is_root { None } else { moved_to(session, &path, &shown, &new)? };
    let (changes, risky) = changes_of(session, &shown, &folder, &new, moved.as_ref())?;
    if risky {
        refuse_another_meaning(session, &folder, &new, moved.as_ref(), &changes)?;
    }
    let before = folders::document_before(session, moved.as_ref().map(|(from, to)| (from, to)))?;
    let now = moved.as_ref().map_or(shown, |(_, to)| to.shown.clone());
    let folder = moved.map(|(from, to)| FolderChange::Renamed { from, to });
    if folder.is_none() && changes.is_empty() {
        return result(session, None, &[], false, &before, named(&new, &now));
    }
    let step = write_step(session, author, command.label, folder, changes.clone())?;
    result(session, step, &changes, false, &before, named(&new, &now))
}

/// The folder and what it becomes, `None` when it has that name already.
fn moved_to(session: &Session, path: &std::path::Path, shown: &str, new: &str) -> Result<Option<(Folder, Folder)>, CommandError> {
    let to = Folder {
        path: path.with_file_name(new),
        shown: shown.rsplit_once('/').map_or_else(|| new.to_owned(), |(above, _)| format!("{above}/{new}")),
    };
    if to.path == path {
        return Ok(None);
    }
    paths::in_project(&*session.ws, &session.root, &to.shown, "name", Wanted::Folder)?;
    if !folders::is_free(session, &to.path, path) {
        return Err(CommandError::of("path.exists", "name", format!("the folder `{}` exists already: choose another name", to.shown)));
    }
    crate::files::refuse_case_twin(session, &to.path, &to.shown, "name", Some(path))?;
    Ok(Some((Folder { path: path.to_path_buf(), shown: shown.to_owned() }, to)))
}

/// The files that the rename changes, where they are after it, and whether something of the project bears the new name already: a
/// `use` could then read as another library.
fn changes_of(
    session: &Session,
    shown: &str,
    folder: &str,
    new: &str,
    moved: Option<&(Folder, Folder)>,
) -> Result<(Vec<Change>, bool), CommandError> {
    let manifest = Manifest::of(session, shown)?;
    let mut manifest_after = manifest.text()?.to_owned();
    // A library whose manifest does not give its name, or that has none, keeps it so.
    if has_key(&manifest_after, "name").map_err(|why| manifest.refused(&why))? {
        manifest_after = with_key(&manifest_after, "name", Some(&quoted(new))).map_err(|why| manifest.refused(&why))?;
    }
    let mut changes: Vec<Change> = Vec::new();
    if let Some((from, _)) = moved {
        let follow = |text: &str, place: &std::path::Path| super::dependencies::with_paths_through(text, place, &from.path, new);
        for (folder, other) in Manifest::of_the_project(session, "folder") {
            if folder == from.path {
                manifest_after = follow(&manifest_after, &folder).map_err(|why| manifest.refused(&why))?;
                continue;
            }
            let after = follow(other.text()?, &folder).map_err(|why| other.refused(&why))?;
            changes.extend(other.becomes(session, after)?);
        }
    }
    changes.splice(0..0, manifest.becomes(session, manifest_after)?);
    let mut risky = false;
    if let Some((checked, names)) = checked_of(session)? {
        let has = |name: &str| name.split('.').any(|segment| segment == new);
        risky = checked.libraries.iter().any(|library| (library.checked && has(&library.name)) || library.imports.keys().any(|name| has(name)));
        let imports = imports_of(checked, folder);
        let unimported: HashMap<&str, usize> = checked
            .libraries
            .iter()
            .filter_map(|target| {
                let called = target.own_name.as_deref().unwrap_or(&target.called);
                Some((called, place_of(called, target, folder)?))
            })
            .collect();
        let imported = imports.values().flatten().filter_map(|(called, place)| Some((called.as_str(), (*place)?)));
        let every = imported.chain(unimported.iter().map(|(called, place)| (*called, *place)));
        let old: HashSet<&str> = every.filter_map(|(called, place)| called.split('.').nth(place)).collect();
        let writes = |_: &str, text: &str| old.iter().any(|name| labcraft_edit::writes_name(text, name));
        let programs = programs_besides(session, &Texts::default(), &["lcf", "lct"], &writes)?;
        let mut files = Files::new();
        for program in &programs {
            files.insert(&program.shown, &program.text);
        }
        let read: HashMap<&str, &CheckedFile> = checked.files.iter().map(|file| (file.shown.as_str(), file)).collect();
        let libraries: HashMap<&str, &DeclaredLibrary> =
            checked.libraries.iter().filter(|library| library.checked).map(|library| (library.name.as_str(), library)).collect();
        // By its folder: a file that does not read has a library too.
        let holder = |file: &str| normalize(file.rsplit_once('/').map_or("", |(folder, _)| folder)).replace('/', ".");
        let renamed = LibraryRename {
            new,
            old: &old,
            imports: &|file| imports.get(&holder(file)),
            unimported: &unimported,
            declares: &|file, name| {
                let (library, name) = (libraries.get(holder(file).as_str()), names.find(name));
                library.zip(name).is_some_and(|(library, name)| library.functions.contains_key(&name) || library.types.contains_key(&name))
            },
            is_other: &|file, id| {
                let meaning = read.get(file).map(|file| file.resolved.of(id));
                matches!(meaning, Some(Meaning::Value(_) | Meaning::Element(_) | Meaning::Category))
            },
        };
        let texts = labcraft_edit::rename_library(&files, &renamed, &session.config.limits).map_err(command_error)?;
        for program in programs {
            if let Some(after) = texts.get(&program.shown) {
                let before = shared_bytes(session, &program.path, program.bytes);
                changes.push(Change { path: program.path, shown: program.shown, before: Some(before), after: Some(after.as_bytes().into()) });
            }
        }
    }
    if let Some((from, to)) = moved {
        changes = folders::moved(changes, from, to);
    }
    Ok((changes, risky))
}

/// Whether a file of the library of `folder`, or of one below it, says the name of that folder for another library: the manifest cannot
/// give the name without changing what the file means (spec 4.2).
pub(super) fn names_another(session: &mut Session, folder: &str) -> Result<bool, CommandError> {
    let root = session.root.clone();
    session.checked(&root)?;
    let folder = normalize(folder).replace('/', ".");
    let name = folder.rsplit('.').next().unwrap_or_default();
    let Some((checked, _)) = checked_of(session)? else { return Ok(false) };
    let another = |(called, target): (&String, &u32)| {
        called.split('.').next() == Some(name)
            && checked.libraries.get(*target as usize).is_some_and(|target| place_of(called, target, &folder).is_none())
    };
    let inside = |library: &&DeclaredLibrary| place_of(&library.name, library, &folder).is_some();
    Ok(checked.libraries.iter().filter(inside).any(|library| library.imports.iter().any(another)))
}

fn segments(name: &str) -> usize {
    if name.is_empty() { 0 } else { name.split('.').count() }
}

/// The place, in `called`, of the segment that names the library of `folder`, when `target`, which it names, is that library or one below
/// it. A name ends with the folders of its library, however it starts: from the root, or from a library that names itself (spec 4.2).
fn place_of(called: &str, target: &DeclaredLibrary, folder: &str) -> Option<usize> {
    let below = target.name.strip_prefix(folder)?;
    let inside = target.checked && (folder.is_empty() || below.is_empty() || below.starts_with('.'));
    inside.then(|| (segments(called) + segments(folder)).checked_sub(segments(&target.name) + 1)).flatten()
}

/// What the files of each library of the project import, by its name, with what a rename of the library of `folder` changes.
fn imports_of(checked: &Checked, folder: &str) -> HashMap<String, Imports> {
    let of = |library: &DeclaredLibrary| {
        let found = library.imports.iter().filter_map(|(called, target)| Some((called, checked.libraries.get(*target as usize)?)));
        found.map(|(called, target)| (called.clone(), place_of(called, target, folder))).collect()
    };
    checked.libraries.iter().filter(|library| library.checked).map(|library| (library.name.clone(), of(library))).collect()
}

/// Checks the project as it would be, and refuses the new name when a `use` would then find another library than now: a folder above a
/// file bears that name, or a library of a `--lib-path` that the project uses.
fn refuse_another_meaning(
    session: &Session,
    folder: &str,
    new: &str,
    moved: Option<&(Folder, Folder)>,
    changes: &[Change],
) -> Result<(), CommandError> {
    let moving = moved.map(|(from, to)| Moved { inner: &*session.ws, from: &from.path, to: &to.path });
    let inner: &dyn Workspace = moving.as_ref().map_or(&*session.ws, |moving| moving);
    let after = check_root_after(session, inner, changes, &session.config.limits);
    let (Some((now, _)), Some((after, _))) = (checked_of(session)?, after.checked.first()) else { return Ok(()) };
    let replaced = |called: &str, place: usize| -> String {
        called.split('.').enumerate().map(|(at, segment)| if at == place { new } else { segment }).collect::<Vec<_>>().join(".")
    };
    let name_after = |library: &DeclaredLibrary| match segments(folder).checked_sub(1) {
        Some(place) if place_of(&library.name, library, folder).is_some() => replaced(&library.name, place),
        _ => library.name.clone(),
    };
    let by_name: HashMap<(&str, bool), &DeclaredLibrary> =
        after.libraries.iter().map(|library| ((library.name.as_str(), library.checked), library)).collect();
    for library in now.libraries.iter().filter(|library| library.checked) {
        let name = name_after(library);
        let same = by_name.get(&(name.as_str(), true));
        for (called, target) in &library.imports {
            let Some(target) = now.libraries.get(*target as usize) else { continue };
            let called_after = place_of(called, target, folder).map_or_else(|| called.clone(), |place| replaced(called, place));
            let found = same.and_then(|library| library.imports.get(&called_after)).and_then(|index| after.libraries.get(*index as usize));
            if !found.is_some_and(|found| found.name == name_after(target) && found.checked == target.checked) {
                let holder = if library.name.is_empty() { "the root".to_owned() } else { format!("the library `{}`", library.name) };
                let message = format!("`{new}` names another library in the files of {holder}, whose `use {called}` would no longer find its own");
                return Err(CommandError::of("name.taken", "name", message));
            }
        }
    }
    Ok(())
}
