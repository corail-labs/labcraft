//! `library.describe` (commands.md 6.7): what the page of a library shows (ide.md 3). Its manifest as it is now, and from the check of
//! the root what it holds, what it uses and what uses it; of a library of `dependencies`, what a check of it where it is says. It changes
//! nothing.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use labcraft_check::{Checked, DeclaredLibrary, LINKED};
use labcraft_graph::{Attached, Decl};
use labcraft_types::{Interner, Name, normalize};
use serde_json::{Map, Value, json};
use toml_edit::{Document, Item};

use super::looking::{self, Held};
use super::members::{self, MAX_USES};
use super::uses::joined;
use crate::error::CommandError;
use crate::files::MAX_READ;
use crate::linked::reading::linked_in;
use crate::params::Params;
use crate::paths::{self, Wanted};
use crate::session::Session;

/// At most this many files for who names a private name *(proposed)*: a library can have thousands of these, and a project
/// thousands of files that name each.
const MAX_OUTSIDE: usize = 10;
/// At most this many functions, and this many types *(proposed)*.
const MAX_DECLARED: usize = 5000;

/// What a file outside the library names of it: each name, with how many times it writes it.
type Named = HashMap<Name, u64>;

pub(crate) fn describe_library(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    if let Some(name) = params.text("folder")?.strip_prefix(LINKED) {
        return describe_linked(session, &normalize(name));
    }
    let (path, folder) = paths::existing_in_project(&*session.ws, &session.root, params.text("folder")?, "folder", Wanted::Folder)?;
    let root = session.root.clone();
    session.checked(&root)?;
    let session = &*session;
    let checked = session.kept_root().and_then(|kept| kept.checked.checked.first());
    let found = checked.and_then(|(checked, names)| Some((checked, names, library_at(checked, &path)?)));
    let Some((checked, names, index)) = found else {
        return Err(CommandError::of(
            "params.invalid",
            "folder",
            format!("the folder `{folder}` is no library: it holds no program and no manifest"),
        ));
    };
    let Some(library) = checked.libraries.get(index as usize) else { return Err(CommandError::internal("the library went away")) };
    let mut said = said_by(session, &path);
    let name = library.given_name.clone().or_else(|| path.file_name().map(|name| normalize(&name.to_string_lossy()).into_owned()));
    said.insert("folder".to_owned(), json!(folder));
    said.insert("file".to_owned(), json!(labcraft_check::manifest::shown(&folder)));
    said.insert("name".to_owned(), json!(name));
    let users = users_of(checked, names, index);
    let prefix = if folder == "." { String::new() } else { format!("{folder}/") };
    let in_it = |file: &String| file.strip_prefix(&prefix).is_some_and(|rest| !rest.contains('/'));
    let unread: Vec<String> = members::unread_under(session, &path, Some(checked)).into_iter().filter(in_it).collect();
    let declared = declared_by(checked, names, (index, library), unread);
    members_said(&mut said, (checked, names, library), &users, (declared, used_by_it(session, checked, library)));
    Ok(Value::Object(said))
}

/// The library `name` of `dependencies`, whose folder is `<linked>/name`, as [`describe_library`] describes one of the project.
fn describe_linked(session: &mut Session, name: &str) -> Result<Value, CommandError> {
    let root = session.root.clone();
    session.checked(&root)?;
    let session = &*session;
    let kept = session.kept_root().and_then(|kept| kept.checked.checked.first());
    let found = kept.and_then(|(checked, names)| {
        let library = linked_in(checked).find(|library| library.seen && library.called == name)?;
        let index = checked.libraries.iter().position(|of| std::ptr::eq(of, library))?;
        Some((checked, names, library, u32::try_from(index).ok()?))
    });
    let Some((checked, names, library, index)) = found else {
        let message = format!("`{}` is no library of `dependencies` that the project finds", labcraft_edit::cut(name));
        return Err(CommandError::of("path.not_found", "folder", message));
    };
    let held = Held::of(session, name, &library.place).ok_or_else(|| {
        let message = format!("the library `{name}` cannot be checked where it is");
        CommandError::of("params.invalid", "folder", message)
    })?;
    let folder = format!("{LINKED}{name}");
    let mut said = said_by(session, &library.place);
    said.insert("folder".to_owned(), json!(folder));
    said.insert("file".to_owned(), json!(labcraft_check::manifest::shown(&folder)));
    said.insert("name".to_owned(), json!(name));
    let users = users_of(checked, names, index);
    let uses = held.uses(session, name)?;
    let (types, functions) = held.declared.into_iter().partition(|declared| declared.is_type);
    let in_the_folder = |list: Vec<looking::Declared>| -> Vec<Declared> {
        let named =
            |looking::Declared { name, file, doc, private, reads, .. }| Declared { name, file: format!("{folder}/{file}"), doc, private, reads };
        list.into_iter().map(named).collect()
    };
    let lists = (in_the_folder(functions), in_the_folder(types));
    members_said(&mut said, (checked, names, library), &users, (lists, uses));
    Ok(Value::Object(said))
}

/// What the library declares, uses, and what uses it, in the answer.
fn members_said(
    said: &mut Map<String, Value>,
    (checked, names, library): (&Checked, &Interner, &DeclaredLibrary),
    users: &BTreeMap<usize, Named>,
    ((functions, types), mut uses): ((Vec<Declared>, Vec<Declared>), Vec<Value>),
) {
    let outside = outside_of(checked, names, library, users);
    let (functions, more_functions) = listed(functions, &outside);
    let (types, more_types) = listed(types, &outside);
    let used_by: Vec<Value> = users.iter().take(MAX_USES).filter_map(|(file, user)| used_by(checked, names, library, *file, user)).collect();
    let more = uses.len() > MAX_USES || users.len() > MAX_USES || users.values().any(|user| user.len() > MAX_USES);
    uses.truncate(MAX_USES);
    said.insert("functions".to_owned(), json!(functions));
    said.insert("types".to_owned(), json!(types));
    said.insert("uses".to_owned(), json!(uses));
    said.insert("used_by".to_owned(), json!(used_by));
    said.insert("truncated".to_owned(), json!(more || more_functions || more_types));
}

/// The library of the project in this folder.
fn library_at(checked: &Checked, path: &Path) -> Option<u32> {
    checked.libraries.iter().position(|library| library.checked && library.place == path).and_then(|index| u32::try_from(index).ok())
}

/// What the manifest says of the head of the page; of one that does not read, `unread`, and why.
fn said_by(session: &Session, folder: &Path) -> Map<String, Value> {
    // It is read as `check` reads it, which the view of its tab follows; what it says of a key that `check` refuses still shows.
    let (manifest, mut unread) = match crate::walk::read_manifest(&*session.ws, folder, &session.config.limits, None) {
        Ok(manifest) => (manifest, None),
        Err(why) => (None, Some(why)),
    };
    let exists = manifest.is_some() || unread.is_some();
    if let Some(text) = &manifest {
        unread = crate::drawings::manifest_read(text).err();
    }
    let document = manifest.as_deref().and_then(|text| Document::parse(text.trim_start_matches('\u{feff}')).ok());
    let text = |item: Option<&Item>| item.and_then(Item::as_str).map(str::to_owned);
    let head = |key: &str| text(document.as_ref().and_then(|document| document.get(key)));
    let part = |table: &str, key: &str| text(document.as_ref().and_then(|document| document.get(table)?.as_table_like()?.get(key)));
    let copied = document.as_ref().is_some_and(|document| document.get("copied_from").is_some_and(|item| item.as_table_like().is_some()));
    // Written from the folder of the library, and shown from that of the project.
    let from = part("copied_from", "path").map(|path| from_the_root(&path, folder, &session.root));
    let said = json!({
        "manifest": exists,
        "text": manifest.as_deref().map(|text| text.get(..text.floor_char_boundary(MAX_READ)).unwrap_or_default()),
        "unread": unread,
        "version": head("version"),
        "description": head("description"),
        "license": head("license"),
        "band": part("mask", "band"),
        "color": part("mask", "color"),
        "copied_from": copied.then(|| json!({ "path": from, "version": part("copied_from", "version") })),
    });
    match said {
        Value::Object(said) => said,
        _ => Map::new(),
    }
}

/// A path that the manifest of `folder` writes, from the root of the project; as written when it is none that goes from there.
fn from_the_root(written: &str, folder: &Path, root: &Path) -> String {
    let target = crate::folders::leads_to(folder, written, None).ok().filter(|_| !written.starts_with('/'));
    target.and_then(|target| paths::relative(root, &target)).unwrap_or_else(|| written.to_owned())
}

/// What each file outside the library at `index` names of it, by the index of the file.
fn users_of(checked: &Checked, names: &Interner, index: u32) -> BTreeMap<usize, Named> {
    let mut users: BTreeMap<usize, Named> = BTreeMap::new();
    for (at, (file, written)) in checked.files.iter().zip(checked.written(names)).enumerate() {
        if file.library == index {
            continue;
        }
        for written in written.iter().filter(|written| written.library == index && written.declared) {
            *users.entry(at).or_default().entry(written.name).or_default() += 1;
        }
    }
    users
}

/// A function or a type of the library, as its page lists it.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct Declared {
    name: String,
    file: String,
    doc: Option<String>,
    private: bool,
    /// Its file reads: one that does not bears the name of its file (R-22).
    reads: bool,
}

/// By private name, the first files outside that name it against `LC2027`, and how many do.
type Outside<'n> = HashMap<&'n str, (Vec<Value>, usize)>;

fn outside_of<'n>(checked: &Checked, names: &'n Interner, library: &DeclaredLibrary, users: &BTreeMap<usize, Named>) -> Outside<'n> {
    let mut outside = Outside::new();
    for (file, user) in users {
        for (name, times) in user.iter().filter(|(name, _)| library.private.contains(name)) {
            let (of_name, count) = outside.entry(names.resolve(*name)).or_default();
            *count += 1;
            if of_name.len() < MAX_OUTSIDE
                && let Some(mut by) = named(checked, names, *file)
            {
                by.insert("errors".to_owned(), json!(times));
                of_name.push(Value::Object(by));
            }
        }
    }
    outside
}

/// The functions, or the types, by their names, with who names a private one; whether some are left out.
fn listed(mut list: Vec<Declared>, outside: &Outside<'_>) -> (Vec<Value>, bool) {
    list.sort();
    let more = list.len() > MAX_DECLARED;
    let entry = |Declared { name, file, doc, private, reads }: Declared| {
        let (by, count) = outside.get(name.as_str()).map_or((&[][..], 0), |(by, count)| (by.as_slice(), *count));
        json!({ "name": name, "file": file, "doc": doc, "private": private, "reads": reads, "outside": by, "outside_count": count })
    };
    (list.into_iter().take(MAX_DECLARED).map(entry).collect(), more)
}

/// The functions and the types of the library of the project, each with its file, those of `unread` included.
fn declared_by(
    checked: &Checked,
    names: &Interner,
    (index, library): (u32, &DeclaredLibrary),
    unread: Vec<String>,
) -> (Vec<Declared>, Vec<Declared>) {
    let (mut functions, mut types) = (Vec::new(), Vec::new());
    for file in checked.files.iter().filter(|file| file.library == index && !checked.block_files.contains(&file.shown)) {
        let (comments, list) = match &file.file.decl {
            Decl::Function(function) => (&function.comments, &mut functions),
            Decl::Extern(function) => (&function.comments, &mut functions),
            Decl::Type(declared) => (&declared.comments, &mut types),
        };
        let name = file.file.decl.name();
        list.push(Declared {
            name: names.resolve(name).to_owned(),
            file: file.shown.clone(),
            doc: doc_of(comments),
            private: library.private.contains(&name),
            reads: true,
        });
    }
    for file in unread {
        let stem = Path::new(&file).file_stem().map(|stem| stem.to_string_lossy().into_owned()).unwrap_or_default();
        let name = normalize(&stem).into_owned();
        let private = names.find(&name).is_some_and(|name| library.private.contains(&name));
        let list = if file.ends_with(".lct") { &mut types } else { &mut functions };
        list.push(Declared { name, file, doc: None, private, reads: false });
    }
    (functions, types)
}

/// The first line of a documentation, cut as a report cuts a text.
fn doc_of(comments: &Attached) -> Option<String> {
    let doc = labcraft_edit::doc_of(comments);
    doc.iter().map(|line| line.trim()).find(|line| !line.is_empty()).map(|line| labcraft_types::cut_text(line).into_owned())
}

/// `{ "function" or "type", "file" }`: what a file declares, by its name from the root.
fn named(checked: &Checked, names: &Interner, file: usize) -> Option<Map<String, Value>> {
    let file = checked.files.get(file)?;
    let library = checked.libraries.get(file.library as usize)?;
    let name = joined(&library.called, names.resolve(file.file.decl.name()));
    let kind = if matches!(file.file.decl, Decl::Type(_)) { "type" } else { "function" };
    let mut named = Map::new();
    named.insert(kind.to_owned(), json!(name));
    named.insert("file".to_owned(), json!(file.shown));
    Some(named)
}

/// What a file outside names of the library, the private names apart.
fn used_by(checked: &Checked, names: &Interner, library: &DeclaredLibrary, file: usize, user: &Named) -> Option<Value> {
    let mut by = named(checked, names, file)?;
    let of = |private: bool| -> BTreeSet<&str> {
        let of_kind = user.keys().filter(|name| library.private.contains(name) == private).map(|name| names.resolve(*name));
        let sorted: BTreeSet<&str> = of_kind.collect();
        sorted.into_iter().take(MAX_USES).collect()
    };
    by.insert("names".to_owned(), json!(of(false)));
    by.insert("private".to_owned(), json!(of(true)));
    Some(Value::Object(by))
}

/// The libraries that its files use, the primitives left out, by name, each with where it comes from.
fn used_by_it(session: &Session, checked: &Checked, library: &DeclaredLibrary) -> Vec<Value> {
    let mut uses: BTreeMap<&str, Value> = BTreeMap::new();
    for (name, index) in &library.imports {
        let Some(used) = checked.libraries.get(*index as usize) else { continue };
        let folder = || paths::relative(&session.root, &used.place);
        let (from, folder) = match &used.linked {
            _ if used.shipped => ("labcraft", None),
            _ if used.checked => ("project", folder()),
            Some(linked) => ("linked", Some(linked.path.clone())),
            None => ("lib_path", folder()),
        };
        uses.insert(name, json!({ "library": name, "from": from, "folder": folder }));
    }
    for (_, name) in &library.missing {
        uses.entry(name).or_insert_with(|| json!({ "library": name, "from": "missing", "folder": null }));
    }
    uses.into_values().collect()
}
