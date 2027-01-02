//! `project.uses` (commands.md 6.2): every use of a function, of a type or of an element of a front panel, in the project.
//! They come from what `check` resolved (architecture 15.2), and are written as `type.uses` writes them.

use labcraft_check::{Checked, TypeName, Use, User, Uses};
use labcraft_graph::Decl;
use labcraft_types::{Interner, Position, Span, TyId, cut_text, normalize};
use serde_json::{Map, Value, json};

use super::members::{self, MAX_USES};
use crate::error::{CommandError, did_you_mean};
use crate::files::{bytes_of, text_of};
use crate::linked::reading::judge_kept;
use crate::params::Params;
use crate::paths::{self, Place, Wanted};
use crate::session::Session;
use crate::shipped::PREFIX;

/// The most uses that a caller can ask *(proposed)*.
pub(crate) const MOST_USES: u64 = 1000;

/// `project.uses`.
pub(crate) fn project_uses(session: &mut Session, params: &Params) -> Result<Value, CommandError> {
    let limit = params.u64("limit").and_then(|limit| usize::try_from(limit).ok()).unwrap_or(MAX_USES);
    match (params.str("function"), params.str("type"), params.str("element")) {
        (Some(function), None, element) => {
            let (function, element) = (normalize(function), element.map(normalize));
            of_function(session, &function, element.as_deref(), limit)
        }
        (None, Some(ty), None) => of_type(session, &normalize(ty), limit),
        (None, None, None) => Err(CommandError::of("params.missing", "function", "name a function in `function`, or a type in `type`")),
        (None, None, Some(_)) => {
            Err(CommandError::of("params.missing", "function", "name in `function` the function whose front panel has the element"))
        }
        (_, Some(_), _) => Err(CommandError::of("params.invalid", "type", "a type is asked alone, without `function` and `element`")),
    }
}

fn of_type(session: &mut Session, ty: &str, limit: usize) -> Result<Value, CommandError> {
    let root = session.root.clone();
    session.checked(&root)?;
    let file = match named_type(session, ty)? {
        Named::Of(file) => file,
        Named::Dependency(of) => return of_dependency(session, ty, of, limit),
    };
    let about = |mut error: CommandError| {
        error.parameter = Some("type".to_owned());
        error
    };
    let place = judge_kept(session, &file, "type", Wanted::File)?;
    let mut found = members::uses_in(session, &place, None, limit, true).map_err(about)?;
    if let Some(found) = found.as_object_mut() {
        // Of a member alone.
        found.remove("unresolved");
    }
    Ok(found)
}

/// What a type asked by its name is.
enum Named {
    /// That of a file of the project, or of a library read only that nothing imports.
    Of(String),
    /// That of a library that the project imports: a shipped one, or one of a `--lib-path`.
    Dependency(TypeName),
}

/// The type that a program of the root names `ty`.
fn named_type(session: &Session, ty: &str) -> Result<Named, CommandError> {
    let (library, _) = split(ty);
    let checked = session.kept_root().and_then(|kept| kept.checked.checked.first());
    if let Some((checked, names)) = checked
        && let Some(of) = checked.type_called(names, ty)
        && let Some(found) = checked.libraries.get(of.library as usize)
    {
        if !found.checked {
            return Ok(Named::Dependency(of));
        }
        if let Some(file) = found.type_files.get(&of.name).and_then(|file| checked.files.get(*file as usize)) {
            return Ok(Named::Of(file.shown.clone()));
        }
    }
    let file = format!("{}.lct", ty.replace('.', "/"));
    // One that does not read: its error says so.
    if exists(session, &file) {
        return Ok(Named::Of(file));
    }
    // A library that the project imports under this name has no such type.
    let imported = checked.is_some_and(|(checked, _)| checked.library_called(library).is_some());
    if let Some(read_only) = read_only_file(session, &file).filter(|_| !imported) {
        return Ok(Named::Of(read_only));
    }
    let of_library = |found: &labcraft_check::DeclaredLibrary, names: &Interner| -> Vec<String> {
        found.types.keys().map(|name| joined(&found.called, names.resolve(*name))).collect()
    };
    let known = checked.map(|(checked, names)| checked.libraries.iter().flat_map(|found| of_library(found, names)).collect()).unwrap_or_default();
    Err(unknown("type", ty, known))
}

/// The uses in the project of a type of a library that it imports.
fn of_dependency(session: &Session, ty: &str, of: TypeName, limit: usize) -> Result<Value, CommandError> {
    let Some((checked, names)) = session.kept_root().and_then(|kept| kept.checked.checked.first()) else {
        return Err(unknown("type", ty, Vec::new()));
    };
    let declared = checked.libraries.get(of.library as usize).and_then(|found| found.types.get(&of.name));
    if declared.is_none_or(|declared| declared.ty == TyId::ERROR) {
        return Err(CommandError::of("params.invalid", "type", format!("`{ty}` has an error in its library, so its uses cannot be told")));
    }
    let found = checked.uses_of_type(names, of, None, limit);
    let (unread, cut) = listed(members::unread(session, Some(checked)));
    let uses = written(session, checked, names, found.uses, true);
    Ok(json!({ "uses": uses, "unread": unread, "truncated": found.truncated || cut }))
}

/// As many of the programs that do not read as an answer lists, and whether there are more.
pub(super) fn listed(mut unread: Vec<String>) -> (Vec<String>, bool) {
    let cut = unread.len() > MAX_USES;
    unread.truncate(MAX_USES);
    (unread, cut)
}

/// The file of this path in a library that the project only reads, `<linked>/meas/raw/twice.lcf` before `<labcraft>/visa/open.lcf`.
fn read_only_file(session: &Session, file: &str) -> Option<String> {
    let linked = format!("{}{file}", labcraft_check::LINKED);
    if matches!(judge_kept(session, &linked, "file", Wanted::File), Ok(Place::Linked { exists: true, .. })) {
        return Some(linked);
    }
    let shipped = format!("{PREFIX}{file}");
    session.config.shipped.file(&shipped).is_some().then_some(shipped)
}

fn of_function(session: &mut Session, function: &str, element: Option<&str>, limit: usize) -> Result<Value, CommandError> {
    let root = session.root.clone();
    session.checked(&root)?;
    let session = &*session;
    let kept = session.kept_root().and_then(|kept| kept.checked.checked.first());
    let unread = members::unread(session, kept.map(|(checked, _)| checked));
    let named = kept.and_then(|(checked, names)| checked.function_called(names, function));
    let found = match (kept, named, element) {
        (Some((checked, names)), Some(named), None) => checked.uses_of_function(names, named, limit),
        (Some((checked, names)), Some(_), Some(element)) => of_element(checked, names, function, element, limit)?,
        _ => {
            let file = format!("{}.lcf", function.replace('.', "/"));
            if unread.contains(&file) {
                let why = format!("`{file}` does not read, so its uses cannot be found: mend it first (`library.check` says what)");
                return Err(CommandError::of("file.unparsed", "function", why));
            }
            // A function of a library read only that nothing imports has no use.
            if element.is_some() || read_only_file(session, &file).is_none() {
                return Err(unknown("function", function, kept.map(|(checked, names)| functions(checked, names)).unwrap_or_default()));
            }
            Uses::default()
        }
    };
    let uses = kept.map(|(checked, names)| written(session, checked, names, found.uses, true)).unwrap_or_default();
    let (unread, cut) = listed(unread);
    Ok(json!({ "uses": uses, "unread": unread, "truncated": found.truncated || cut }))
}

fn of_element(checked: &Checked, names: &Interner, function: &str, element: &str, limit: usize) -> Result<Uses, CommandError> {
    // Only the files of the project are there: a function of a library has no element that the project uses.
    let Some(file) = checked.function_named(function, names) else {
        return Err(CommandError::of("params.invalid", "function", format!("`{function}` is no function of the project with a front panel")));
    };
    let found = names.find(element).and_then(|element| checked.uses_of_element(names, file, element, limit));
    found.ok_or_else(|| {
        let items = checked.files.get(file).and_then(|file| file.file.panel.as_ref()).into_iter().flat_map(|panel| &panel.items);
        let known: Vec<&str> = items.map(|item| names.resolve(item.name)).collect();
        let message = format!("the front panel of `{function}` has no element `{element}`{}", did_you_mean(element, &known));
        CommandError::of("params.invalid", "element", message).expecting(&known)
    })
}

fn split(name: &str) -> (&str, &str) {
    name.rsplit_once('.').unwrap_or(("", name))
}

/// The name of a function or of a type from the root, in the library that a file of the root calls `library`.
pub(super) fn joined(library: &str, name: &str) -> String {
    if library.is_empty() { name.to_owned() } else { format!("{library}.{name}") }
}

fn functions(checked: &Checked, names: &Interner) -> Vec<String> {
    checked.libraries.iter().flat_map(|found| found.functions.keys().map(|name| joined(&found.called, names.resolve(*name)))).collect()
}

fn unknown(what: &str, name: &str, mut known: Vec<String>) -> CommandError {
    known.sort_unstable();
    let known: Vec<&str> = known.iter().map(String::as_str).collect();
    let near = did_you_mean(name, &known);
    CommandError::of("params.invalid", what, format!("unknown {what} `{name}`: not one of the project nor of a shipped library{near}"))
}

fn exists(session: &Session, file: &str) -> bool {
    matches!(paths::judge(&*session.ws, &session.root, file, "type", Wanted::File, false), Ok(Place::Project { exists: true, .. }))
}

/// Each use as the commands write it: the function or the type, its file, what uses it there as an editing command names it
/// (commands.md 9.2), and its line; `with_text`, the first line of its text too.
pub(super) fn written(session: &Session, checked: &Checked, names: &Interner, uses: Vec<Use>, with_text: bool) -> Vec<Value> {
    let mut texts = Texts::default();
    let one = |found: Use| {
        let file = checked.files.get(found.file as usize)?;
        let mut written = place_of(checked, names, &found)?;
        if let Some(span) = found.span.filter(|_| with_text)
            && let Some(text) = texts.first_line(session, &file.shown, span)
        {
            written.insert("text".to_owned(), json!(text));
        }
        Some(Value::Object(written))
    };
    uses.into_iter().filter_map(one).collect()
}

/// What uses it, as [`written`] writes it, without its text.
pub(super) fn place_of(checked: &Checked, names: &Interner, found: &Use) -> Option<Map<String, Value>> {
    let file = checked.files.get(found.file as usize)?;
    let library = checked.libraries.get(file.library as usize)?;
    let (kind, name) = match &file.file.decl {
        Decl::Function(function) => ("function", function.name),
        Decl::Extern(function) => ("function", function.name),
        Decl::Type(declared) => ("type", declared.name),
    };
    let mut written = Map::new();
    written.insert(kind.to_owned(), json!(joined(&library.name, names.resolve(name))));
    written.insert("file".to_owned(), json!(file.shown));
    match &found.user {
        User::Value(name) => written.insert("value".to_owned(), json!(names.resolve(*name))),
        User::Node(node) => written.insert("node".to_owned(), json!(node)),
        User::Input(name) => written.insert("terminal".to_owned(), json!(format!("input {}", names.resolve(*name)))),
        User::Output(name) => written.insert("terminal".to_owned(), json!(format!("output {}", names.resolve(*name)))),
        User::Element(name) => written.insert("element".to_owned(), json!(names.resolve(*name))),
        User::Type | User::Function => None,
    };
    written.insert("line".to_owned(), json!(found.line));
    Some(written)
}

/// The text of the file of the last use, for those after it in the same file, and how far into a line the last one was: a
/// line can hold a thousand inputs.
#[derive(Default)]
pub(super) struct Texts {
    file: String,
    text: String,
    /// Where each line starts.
    lines: Vec<usize>,
    /// A line, a column of it, and the byte where that column is.
    at: (u32, u32, usize),
}

impl Texts {
    /// The first line of what `span` covers in this file, cut as a message is; `None` for a file that no longer reads.
    fn first_line(&mut self, session: &Session, shown: &str, span: Span) -> Option<String> {
        let length = if span.end.line == span.start.line { span.end.column.saturating_sub(span.start.column) as usize } else { usize::MAX };
        Some(cut_line(self.from(session, shown, span.start)?, length))
    }

    /// The whole text of this file.
    pub fn whole(&mut self, session: &Session, shown: &str) -> Option<&str> {
        self.read(session, shown)?;
        Some(&self.text)
    }

    fn read(&mut self, session: &Session, shown: &str) -> Option<()> {
        if self.file != shown {
            let place = judge_kept(session, shown, "file", Wanted::File).ok()?;
            let (bytes, _) = bytes_of(session, &place, "file").ok()?;
            self.text = text_of(bytes, "file", shown).ok()?;
            shown.clone_into(&mut self.file);
            self.lines = std::iter::once(0).chain(self.text.match_indices('\n').map(|(at, _)| at + 1)).collect();
            self.at = (0, 0, 0);
        }
        Some(())
    }

    /// The text of this file from `start` on.
    pub fn from(&mut self, session: &Session, shown: &str, start: Position) -> Option<&str> {
        self.read(session, shown)?;
        let (line, column) = (start.line, start.column);
        let (from, start) = match self.at {
            (last, passed, at) if last == line && passed <= column => (passed, at),
            _ => (1, *self.lines.get(usize::try_from(line).ok()?.checked_sub(1)?)?),
        };
        let rest = self.text.get(start..)?;
        let skipped: usize = rest.chars().take(column.saturating_sub(from) as usize).map(char::len_utf8).sum();
        self.at = (line, column, start + skipped);
        rest.get(skipped..)
    }
}

/// At most `length` letters of the first line of `text`, cut as a message is.
fn cut_line(text: &str, length: usize) -> String {
    // One more than a cut keeps, so that it is seen as cut.
    let shown: String = text.chars().take_while(|letter| *letter != '\n').take(length.min(labcraft_types::MAX_TEXT + 1)).collect();
    cut_text(shown.trim_end()).into_owned()
}
