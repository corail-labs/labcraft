//! The uses of a type and of its members (commands.md 6.7): the places that `type.rename_member` rewrites, those that
//! nothing tells, and `type.uses`, which only reads. Both ask `check` (architecture 15.2).

use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;

use labcraft_check::{Checked, DeclaredLibrary, MemberPlaces, TypeName, TypeUses, UnresolvedPlaces};
use labcraft_types::Interner;
use serde_json::{Value, json};

use super::command_error;
use super::uses::written;
use crate::error::CommandError;
use crate::files::{bytes_of, text_of};
use crate::linked::{ReadOnlyKind, read_only_path};
use crate::params::Params;
use crate::paths::{Place, Wanted};
use crate::session::Session;

/// At most this many uses in a result, this many unresolved places and this many files, then `truncated` (commands.md 6.7,
/// `type.uses`).
pub(crate) const MAX_USES: usize = 200;

/// The type that `file` declares, by its path as the project shows it.
fn type_of(checked: &Checked, file: &str) -> Option<TypeName> {
    checked.type_of_file(checked.files.iter().position(|found| found.shown == file)?)
}

/// Where each file of the check names the member `member` of the type of `file`; the file of the error when the type, or one
/// that it holds, has one.
pub(super) fn places(checked: &Checked, names: &Interner, file: &str, member: &str) -> Result<BTreeMap<String, MemberPlaces>, Option<String>> {
    let of = type_of(checked, file).filter(|of| checked.knows_members_of(*of)).ok_or_else(|| fault(checked, names, file))?;
    let mut found: BTreeMap<String, MemberPlaces> = checked.files.iter().map(|file| (file.shown.clone(), MemberPlaces::default())).collect();
    for (index, places) in names.find(member).map(|member| checked.places_of_member(names, of, member)).unwrap_or_default() {
        if let Some(file) = checked.files.get(index as usize) {
            found.insert(file.shown.clone(), places);
        }
    }
    Ok(found)
}

/// The file of the error that the type of `file` has, or a type that it holds.
fn fault(checked: &Checked, names: &Interner, file: &str) -> Option<String> {
    let index = checked.files.iter().position(|found| found.shown == file)?;
    checked.files.get(checked.fault_of_type(names, index)?).map(|found| found.shown.clone())
}

/// `[{ "file", "line" }]`, the places whose type nothing tells.
fn unresolved_json(checked: &Checked, unresolved: &UnresolvedPlaces) -> Value {
    let place = |(file, line): &(u32, u32)| checked.files.get(*file as usize).map(|file| json!({ "file": file.shown, "line": line }));
    unresolved.places.iter().filter_map(place).collect()
}

/// After `type.rename_member`: `unresolved`, the places that still write the old name after a value whose type nothing
/// tells, in the files as they are now; `truncated` when there are more than [`MAX_USES`].
pub(super) fn add_unresolved(session: &Session, params: &Params, result: &mut Value) {
    let (file, member) = (params.str("file").unwrap_or_default(), params.str("member").unwrap_or_default());
    let shown = super::type_target(session, file).map(|target| target.shown).unwrap_or_default();
    let found = session.kept_root().and_then(|kept| kept.checked.checked.first()).and_then(|(checked, names)| {
        let found = checked.uses_of_type(names, type_of(checked, &shown)?, Some(names.find(member)?), MAX_USES);
        Some((unresolved_json(checked, &found.unresolved), found.unresolved.truncated))
    });
    let (places, more) = found.unwrap_or((json!([]), false));
    let Some(result) = result.as_object_mut() else { return };
    result.insert("unresolved".to_owned(), places);
    if more {
        result.insert("truncated".to_owned(), json!(true));
    }
}

/// The programs of the project that the check did not read, which say nothing of what they use.
pub(super) fn unread(session: &Session, checked: Option<&Checked>) -> Vec<String> {
    unread_under(session, &session.root, checked)
}

/// [`unread`], of those of this folder of the project and of the folders under it.
pub(super) fn unread_under(session: &Session, folder: &PathBuf, checked: Option<&Checked>) -> Vec<String> {
    let walked = crate::walk::walk(&*session.ws, std::slice::from_ref(folder), Some(&session.root), &session.config.limits);
    let read: HashSet<&str> = checked
        .into_iter()
        .flat_map(|checked| checked.files.iter().map(|file| file.shown.as_str()).chain(checked.block_files.iter().map(String::as_str)))
        .collect();
    let shown = walked.files.into_iter().map(|file| file.shown).chain(walked.refused.into_iter().map(|file| file.shown));
    let mut unread: Vec<String> = shown.filter(|shown| !read.contains(shown.as_str())).collect();
    unread.sort_unstable();
    unread
}

/// `type.uses`: what uses a type of the project or of a library that it only reads, or one of its members, in the project.
pub(crate) fn uses(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let place = crate::linked::reading::judge(session, params.text("file")?, "file", Wanted::File)?;
    uses_in(session, &place, params.str("member"), MAX_USES, false)
}

/// What `type.uses` returns for the type of this file, at most `limit` uses; `with_text`, each with its text, for
/// `project.uses`.
pub(super) fn uses_in(session: &mut Session, place: &Place, member: Option<&str>, limit: usize, with_text: bool) -> Result<Value, CommandError> {
    let (bytes, shown) = bytes_of(session, place, "file")?;
    super::refuse_no_type(std::path::Path::new(&shown), &shown)?;
    let text = text_of(bytes, "file", &shown)?;
    let members = labcraft_edit::members_of(&shown, &text, &session.config.limits).map_err(command_error)?;
    if let Some(member) = member {
        let Some(known) = &members else {
            return Err(CommandError::of("params.invalid", "member", "the type is an alias or opaque: it has no member (spec 3.2)"));
        };
        let wanted = labcraft_types::normalize(member);
        if !known.iter().any(|name| *name == wanted) {
            return Err(command_error(labcraft_edit::unknown_member(member, known)));
        }
    }
    let root = session.root.clone();
    let replaced = matches!(place, Place::Shipped(_)) && replaces(session, &shown);
    session.checked(&root)?;
    let session = &*session;
    let kept = session.kept_root().and_then(|kept| kept.checked.checked.first());
    let mut unread = unread(session, kept.map(|(checked, _)| checked));
    let mut truncated = unread.len() > MAX_USES;
    unread.truncate(MAX_USES);
    // A root that did not read at all has no use to give.
    let Some((checked, names)) = kept else {
        return Ok(json!({ "uses": [], "unresolved": [], "unread": unread, "truncated": truncated }));
    };
    let of = match place {
        Place::Project { .. } => type_of(checked, &shown),
        Place::Shipped(_) if replaced => None,
        Place::Shipped(_) | Place::Linked { .. } => read_only_type(checked, names, &shown),
    };
    let of = match (of, place) {
        (Some(of), _) if members.is_none() || checked.knows_members_of(of) => Some(of),
        // A type of a library read only that nothing imports has no use.
        (None, Place::Shipped(_) | Place::Linked { .. }) => None,
        _ => return Err(command_error(labcraft_edit::uses_unknown(&shown, fault(checked, names, &shown).as_deref()))),
    };
    let found = match (of, member.map(|member| names.find(member))) {
        (Some(of), None) => checked.uses_of_type(names, of, None, limit),
        (Some(of), Some(Some(member))) => checked.uses_of_type(names, of, Some(member), limit),
        _ => TypeUses::default(),
    };
    truncated |= found.truncated || found.unresolved.truncated;
    let uses = written(session, checked, names, found.uses, with_text);
    let unresolved = unresolved_json(checked, &found.unresolved);
    Ok(json!({ "uses": uses, "unresolved": unresolved, "unread": unread, "truncated": truncated }))
}

/// Whether a library of a `--lib-path` takes the name of the shipped library of this file for the project (`docs/cli.md`,
/// section 3): the project then uses that one. A folder of the project does too, which the check says.
fn replaces(session: &Session, shown: &str) -> bool {
    let Some(library) = session.config.shipped.library_of_file(shown) else { return false };
    let folder = library.folder();
    let is_folder = |path: std::path::PathBuf| session.ws.metadata(&path).is_ok_and(|found| found.kind == crate::workspace::Kind::Folder);
    session.config.lib_paths.iter().any(|root| is_folder(root.join(&folder)))
}

/// The type of a file that the project only reads, `<labcraft>/visa/Session.lct`, among the dependencies of the check: the file bears its name
/// (R-22).
fn read_only_type(checked: &Checked, names: &Interner, shown: &str) -> Option<TypeName> {
    let (kind, below) = read_only_path(shown)?;
    let (folder, file) = below.rsplit_once('/')?;
    let name = names.find(file.strip_suffix(".lct")?)?;
    let library = labcraft_types::normalize(folder).replace('/', ".");
    let is_it = |found: &DeclaredLibrary| match kind {
        ReadOnlyKind::Shipped => found.shipped && found.name == library,
        ReadOnlyKind::Linked => found.linked.is_some() && found.called == library,
    };
    let index = checked.libraries.iter().position(|found| is_it(found) && found.types.contains_key(&name))?;
    Some(TypeName { library: u32::try_from(index).ok()?, name })
}
