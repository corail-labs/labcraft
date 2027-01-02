//! `library.look` (commands.md 6.7 and 9.12): what the library of a folder outside the project holds, and what `library.add` would do with it
//! or why it would refuse it. It writes nothing. The dialog `Add library` shows it before the click (ide.md 4).

use std::collections::BTreeMap;
use std::path::Path;

use labcraft_check::{Checked, DeclaredLibrary};
use labcraft_types::{Interner, normalize};
use serde_json::{Value, json};

use super::library::checked_of;
use super::linking::{Key, first_of, name_of, would_add};
use crate::error::CommandError;
use crate::folders::{library_of, locate};
use crate::functions::entries_of;
use crate::linked::reading::walk_library;
use crate::params::Params;
use crate::paths;
use crate::session::Session;
use crate::view::{GHOST, block_alone, check_alone, ghost_using};
use crate::walk;

/// At most this many functions, and this many types *(proposed)*.
const MAX_DECLARED: usize = 5000;
/// At most this many blocks drawn *(proposed)*, those of the first public functions.
const MAX_BLOCKS: usize = 64;
/// At most this many inputs and outputs in all the blocks drawn *(proposed)*: a file of a few hundred KB can declare thousands, and its
/// drawing takes far more.
const MAX_TERMINALS: usize = 4096;

pub(crate) fn look_at_library(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let folder = paths::folder_outside(&*session.ws, &session.root, params.text("from")?, "from")?;
    let (name, says) = name_of(session, &folder)?;
    session.root_check_document()?;
    let session = &*session;
    let (link, copy) = would_add(session, &name, &folder);
    let held = Held::of(session, &name, &folder).ok_or_else(|| {
        let message = format!("the library `{name}` cannot be checked where it is");
        CommandError::of("params.invalid", "from", message)
    })?;
    let (mut functions, types): (Vec<&Declared>, Vec<&Declared>) = held.declared.iter().partition(|declared| !declared.is_type);
    let truncated = functions.len() > MAX_DECLARED || types.len() > MAX_DECLARED;
    functions.truncate(MAX_DECLARED);
    let mut left = if params.bool("blocks") { MAX_BLOCKS } else { 0 };
    let mut terminals = MAX_TERMINALS;
    let with_block = |declared: &Declared| {
        let mut entry = declared.to_json();
        if let Some(entry) = entry.as_object_mut().filter(|_| left > 0 && declared.reads && !declared.private) {
            left -= 1;
            let block = terminals.checked_sub(declared.terminals).and_then(|rest| {
                terminals = rest;
                held.block(session, &format!("{name}.{}", declared.name))
            });
            entry.insert("block".to_owned(), block.unwrap_or(Value::Null));
        }
        entry
    };
    Ok(json!({
        "name": name,
        "folder": shown(session, &folder),
        "version": says.version,
        "description": says.description,
        "functions": functions.into_iter().map(with_block).collect::<Vec<_>>(),
        "types": types.into_iter().take(MAX_DECLARED).map(Declared::to_json).collect::<Vec<_>>(),
        "uses": held.uses(session, &name)?,
        "truncated": truncated,
        "link": link,
        "copy": copy,
    }))
}

/// A folder from the root of the project; whole when no relative path leads there, as from another drive.
fn shown(session: &Session, folder: &Path) -> String {
    paths::relative(&session.root, folder).unwrap_or_else(|| walk::slashed(&labcraft_runtime::io::plain(folder)))
}

/// A function or a type directly in the folder of a library.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Declared {
    pub(super) name: String,
    pub(super) file: String,
    pub(super) is_type: bool,
    pub(super) doc: Option<String>,
    pub(super) private: bool,
    /// Its file reads: one that does not bears the name of its file (R-22).
    pub(super) reads: bool,
    /// Its inputs and outputs.
    terminals: usize,
}

impl Declared {
    fn to_json(&self) -> Value {
        json!({ "name": self.name, "file": self.file, "doc": self.doc, "private": self.private, "reads": self.reads })
    }
}

/// A library checked as a folder of a project that holds nothing else but a file that uses it: what it declares, as that file names it.
pub(super) struct Held {
    checked: Checked,
    names: Interner,
    /// By name.
    pub(super) declared: Vec<Declared>,
}

impl Held {
    pub(super) fn of(session: &Session, name: &str, folder: &Path) -> Option<Held> {
        let limits = &session.config.limits;
        let mut walked = walk_library(session, folder, name, limits, walk::BOUNDS.files);
        let found = walked.files.iter().map(|found| &found.shown).chain(walked.refused.iter().map(|refused| &refused.shown));
        let directly = |shown: &String| Some(shown.strip_prefix(name)?.strip_prefix('/')?.to_owned()).filter(|file| !file.contains('/'));
        let files: Vec<String> = found.filter_map(directly).collect();
        let mut library = library_of(&*session.ws, folder, name, &mut walked, limits, None)?;
        name.clone_into(&mut library.name);
        let mut root = ghost_using(name);
        root.sub_libraries.push(library);
        let (checked, mut names) = check_alone(session, root, false, limits, None)?;
        let declared = declared_by(&checked, &mut names, name, files)?;
        Some(Held { checked, names, declared })
    }

    /// The block of a call of one of its functions, drawn as `functions.block` draws it; none for one that fails to draw.
    fn block(&self, session: &Session, name: &str) -> Option<Value> {
        let ghost = self.checked.files.iter().position(|file| file.shown == GHOST)?;
        block_alone(session, &self.checked, ghost, &self.names, name)
    }

    /// The libraries that its files and those of its sub-libraries use, its own and the primitives left out, by name: `from` says where each
    /// comes from, `missing` for one that neither the library nor the project gives.
    pub(super) fn uses(&self, session: &Session, name: &str) -> Result<Vec<Value>, CommandError> {
        let now = checked_of(session)?.map(|(now, _)| now);
        let is_of_it = |library: &&DeclaredLibrary| library.checked && first_of(&library.called) == name;
        let mut uses = BTreeMap::new();
        for library in self.checked.libraries.iter().filter(is_of_it) {
            for (called, index) in &library.imports {
                let Some(used) = self.checked.libraries.get(*index as usize) else { continue };
                let from = match Key::of(used) {
                    Key::Ours(_) => continue,
                    Key::Linked(_) => "linked",
                    Key::Shipped(_) => "labcraft",
                    Key::Path(_) => "lib_path",
                };
                uses.insert(called, (from, (!used.shipped).then(|| shown(session, &used.place))));
            }
            for (_, called) in &library.missing {
                let given = now.and_then(|now| given_by(session, now, called));
                uses.entry(called).or_insert_with(|| given.unwrap_or(("missing", None)));
            }
        }
        // An entry that leads nowhere is said by its manifest, not by the files that use it.
        let reports = std::iter::once(&self.checked.report).chain(self.checked.dependencies.iter().map(|dependency| &dependency.report));
        let of_its_own = |file: &str| file.strip_prefix(name).is_some_and(|below| below.starts_with('/'));
        let lost: Vec<&str> = reports
            .flat_map(|report| report.diagnostics())
            .filter(|diagnostic| of_its_own(&diagnostic.file))
            .filter_map(labcraft_check::lost_by)
            .collect();
        let mut uses: BTreeMap<&str, _> = uses.into_iter().map(|(called, from)| (called.as_str(), from)).collect();
        for called in lost {
            uses.entry(called).or_insert(("missing", None));
        }
        Ok(uses.into_iter().map(|(called, (from, folder))| json!({ "library": called, "from": from, "folder": folder })).collect())
    }
}

/// What the library `name` declares in `files`, those directly in its folder, read or not.
fn declared_by(checked: &Checked, names: &mut Interner, name: &str, files: Vec<String>) -> Option<Vec<Declared>> {
    let index = checked.libraries.iter().position(|library| library.checked && library.called == name)?;
    let private = checked.libraries.get(index)?.private.iter().map(|own| names.resolve(*own).to_owned()).collect();
    let own = checked.files.iter().filter(|file| file.library as usize == index);
    let read: Vec<_> = own.map(|file| (&file.file, file.shown.as_str())).collect();
    let mut entries: BTreeMap<String, _> =
        entries_of(name, &read, names, None, &private).into_iter().filter_map(|entry| Some((entry.file.clone()?, entry))).collect();
    let of_file = |file: String| {
        let is_type = file.ends_with(".lct");
        match entries.remove(&format!("{name}/{file}")) {
            Some(entry) => {
                let terminals = entry.terminals();
                let own = entry.name.rsplit('.').next().unwrap_or_default().to_owned();
                let doc = entry.doc.into_iter().next().filter(|line| !line.is_empty());
                Declared { name: own, file, is_type, doc, private: entry.private, reads: true, terminals }
            }
            None => {
                let own = normalize(file.rsplit_once('.').map_or(file.as_str(), |(stem, _)| stem)).into_owned();
                let is_private = private.contains(&own);
                Declared { name: own, file, is_type, doc: None, private: is_private, reads: false, terminals: 0 }
            }
        }
    };
    let mut declared: Vec<Declared> = files.into_iter().map(of_file).collect();
    declared.sort();
    Some(declared)
}

/// Where the project finds a library that another one lacks, and its folder: by an entry of its own, or in a folder of its own, which a copy
/// alone would see. A sub-library is looked for on the disk: no check reads one that nothing uses.
fn given_by(session: &Session, now: &Checked, called: &str) -> Option<(&'static str, Option<String>)> {
    let found = now.libraries.iter().find(|library| library.seen && !library.called.is_empty() && library.called == first_of(called))?;
    let from = match Key::of(found) {
        Key::Ours(_) => "project",
        Key::Linked(_) => "linked",
        _ => return None,
    };
    let folder = match called.split_once('.') {
        None => found.place.clone(),
        Some((_, below)) => locate(&*session.ws, &found.place, below).ok()??,
    };
    let holds = walk::walk_as(&*session.ws, &folder, ".", &session.config.limits).reached().next().is_some();
    holds.then(|| (from, Some(shown(session, &folder))))
}
