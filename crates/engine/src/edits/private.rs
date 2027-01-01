//! The list `private` of the manifest of a library (spec 4.4) kept right by `function.rename`, `type.rename` and `file.delete`, in
//! their step (commands.md 9.12). The text of the manifest changes at the name alone: the rest stays, byte for byte.

use std::collections::HashSet;
use std::ops::Range;

use labcraft_types::normalize;
use toml_edit::{Document, Value};

use super::bytes_now;
use super::manifest::{Manifest, quoted, with_key};
use crate::error::CommandError;
use crate::history::Change;
use crate::paths::{self, Wanted};
use crate::session::Session;

/// What the manifest becomes when what the file `shown` declares is renamed `new`: nothing when its list does not hold it.
pub(crate) fn renamed(session: &mut Session, shown: &str, new: &str) -> Result<Option<Change>, CommandError> {
    let Some(manifest) = manifest_of(session, shown, "file")? else { return Ok(None) };
    let (name, only) = declared(session, shown)?;
    // Another file that declares the name, a mistake that `check` says (`LC2013`, `LC2023`), stays private.
    let what = if only { Becomes::Named(new) } else { Becomes::Beside(new) };
    change(session, manifest, &[&name], what)
}

/// What the manifest becomes when the file `shown` goes: nothing when its list does not hold what the file declares, or when
/// another file declares it too.
pub(crate) fn deleted(session: &mut Session, shown: &str) -> Result<Option<Change>, CommandError> {
    let Some(manifest) = manifest_of(session, shown, "path")? else { return Ok(None) };
    match declared(session, shown)? {
        (name, true) => change(session, manifest, &[&name], Becomes::Nothing),
        _ => Ok(None),
    }
}

/// What the manifest of the library in `folder` becomes when these names go from its list: nothing when it holds none of them.
pub(super) fn without(session: &Session, folder: &str, names: &[String]) -> Result<Option<Change>, CommandError> {
    let Some(manifest) = manifest_in(session, folder, "files")? else { return Ok(None) };
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    change(session, manifest, &names, Becomes::Nothing)
}

/// The manifest of the library of the program file `shown`; none when it surely has no list `private`, which costs no check of the project.
fn manifest_of(session: &Session, shown: &str, parameter: &'static str) -> Result<Option<Manifest>, CommandError> {
    if !shown.ends_with(".lcf") && !shown.ends_with(".lct") {
        return Ok(None);
    }
    manifest_in(session, shown.rsplit_once('/').map_or("", |(folder, _)| folder), parameter)
}

/// [`manifest_of`] for the library in `folder`.
fn manifest_in(session: &Session, folder: &str, parameter: &'static str) -> Result<Option<Manifest>, CommandError> {
    // A manifest that a link leads out of the project is not read by the check either: nothing is private.
    let given = labcraft_check::manifest::shown(folder);
    let Ok((path, shown, _)) = paths::in_project(&*session.ws, &session.root, &given, parameter, Wanted::Manifest) else { return Ok(None) };
    let unread = |error: CommandError| CommandError::of(error.code, parameter, format!("`{shown}`: {}", error.message));
    let Some(bytes) = bytes_now(session, &path).map_err(unread)? else { return Ok(None) };
    let text = String::from_utf8_lossy(&bytes);
    let without = Document::parse(text.trim_start_matches('\u{feff}')).is_ok_and(|read| read.get("private").is_none());
    Ok((!without).then(|| Manifest::read(path, shown, bytes, parameter)))
}

/// The name that a program file declares, or may declare when it does not read (R-22), and whether no other file of its library
/// does or may.
fn declared(session: &mut Session, shown: &str) -> Result<(String, bool), CommandError> {
    let file = shown.rsplit_once('/').map_or(shown, |(_, file)| file);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let root = session.root.clone();
    session.checked(&root)?;
    let kept = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
    let declares = kept.checked.checked.iter().find_map(|(checked, names)| {
        let found = checked.files.iter().find(|file| file.shown == shown)?;
        Some(names.resolve(found.file.decl.name()).to_owned())
    });
    let name = declares.unwrap_or_else(|| normalize(stem).into_owned());
    let folder = shown.strip_suffix(file).unwrap_or_default();
    let another = declared_in(session, folder, &name, Some(shown))?;
    Ok((name, !another))
}

/// Whether the library of `folder` has a function or a type `name`.
pub(super) fn has(session: &mut Session, folder: &str, name: &str) -> Result<bool, CommandError> {
    if !labcraft_format::is_name(name) {
        return Ok(false);
    }
    let root = session.root.clone();
    session.checked(&root)?;
    let prefix = if folder == "." { String::new() } else { format!("{folder}/") };
    declared_in(session, &prefix, name, None)
}

/// Whether a file directly in the folder that `prefix` ends, but `except`, declares `name`, or may, when a file of that name does not read
/// (R-22). The check of the root was just made.
fn declared_in(session: &Session, prefix: &str, name: &str, except: Option<&str>) -> Result<bool, CommandError> {
    let kept = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
    let of_the_library = |shown: &str| Some(shown) != except && shown.strip_prefix(prefix).is_some_and(|rest| !rest.contains('/'));
    let mut read = HashSet::new();
    for (checked, names) in &kept.checked.checked {
        for file in checked.files.iter().filter(|file| of_the_library(&file.shown)) {
            if names.resolve(file.file.decl.name()) == name {
                return Ok(true);
            }
            read.insert(file.shown.as_str());
        }
    }
    // A name that no file can bear is not looked for on the disk.
    let may = |shown: String| {
        let path = session.root.join(&shown);
        Some(shown.as_str()) != except
            && !read.contains(shown.as_str())
            && session.ws.metadata(&path).is_ok()
            && crate::external::same_name(session, &path)
    };
    Ok(!name.contains(['/', '\\', '.']) && ["lcf", "lct"].into_iter().map(|extension| format!("{prefix}{name}.{extension}")).any(may))
}

/// What a name of the list becomes.
#[derive(Clone, Copy)]
enum Becomes<'a> {
    Named(&'a str),
    /// It stays, and this one joins it.
    Beside(&'a str),
    Nothing,
}

/// The manifest once each of `names` of its list becomes `what`.
fn change(session: &Session, manifest: Manifest, names: &[&str], what: Becomes<'_>) -> Result<Option<Change>, CommandError> {
    // A manifest that cannot be read, and that writes none of them, has nothing to follow them.
    let unread = |why: &str| match names.iter().find(|name| labcraft_edit::writes_name(&manifest.lossy(), name)) {
        Some(name) => {
            let message = format!("{why}: its list `private` may hold `{}`, and cannot follow. Nothing is written", labcraft_edit::cut(name));
            Err(manifest.refused(&message))
        }
        None => Ok(None),
    };
    let Ok(text) = manifest.text() else { return unread("is not UTF-8") };
    match written(text, names, what) {
        Ok(Some(after)) => manifest.becomes(session, after),
        Ok(None) => Ok(None),
        Err(()) => unread("is not TOML"),
    }
}

/// The manifest with `name` in its list, or out of it: `Err` says why it cannot be, after its name.
pub(super) fn listed(manifest: &str, name: &str, private: bool) -> Result<String, String> {
    if !private {
        let after = written(manifest, &[name], Becomes::Nothing).map_err(|()| "is not TOML, and cannot be written".to_owned())?;
        return Ok(after.unwrap_or_else(|| manifest.to_owned()));
    }
    let document = Document::parse(manifest).map_err(|_| "is not TOML, and cannot be written".to_owned())?;
    let Some(item) = document.get("private") else { return with_key(manifest, "private", Some(&format!("[{}]", quoted(name)))) };
    let Some((list, place)) = item.as_array().and_then(|list| Some((list, list.span()?))) else {
        return Err("has a `private` that is not a list of names: change it in the text first".to_owned());
    };
    if list.iter().any(|value| value.as_str().is_some_and(|text| normalize(text) == name)) {
        return Ok(manifest.to_owned());
    }
    let mut after = manifest.to_owned();
    let Some(last) = list.iter().last().and_then(Value::span) else {
        after.insert_str(place.start + 1, &quoted(name));
        return Ok(after);
    };
    let quote = if manifest.get(last.start..).is_some_and(|text| text.starts_with('\'')) { '\'' } else { '"' };
    let start = line_start(manifest, last.start);
    let indent = manifest.get(start..last.start).unwrap_or_default();
    let comma = comma_after(manifest, last.end);
    let end = line_end(manifest, comma.map_or(last.end, |comma| comma + 1));
    // On a line of its own when the last one is, and the list goes on under it.
    if indent.trim().is_empty() && end < place.end {
        let line = if manifest.get(..end).is_some_and(|text| text.ends_with("\r\n")) { "\r\n" } else { "\n" };
        let ending = if comma.is_some() { "," } else { "" };
        after.insert_str(end, &format!("{indent}{quote}{name}{quote}{ending}{line}"));
        if comma.is_none() {
            after.insert(last.end, ',');
        }
    } else {
        after.insert_str(last.end, &format!(", {quote}{name}{quote}"));
    }
    Ok(after)
}

/// The manifest with its list changed, where it holds one of `names`: `None` when it holds none, and an error when it is not TOML.
fn written(manifest: &str, names: &[&str], what: Becomes<'_>) -> Result<Option<String>, ()> {
    // A byte order mark is kept as written.
    let bom = manifest.len() - manifest.trim_start_matches('\u{feff}').len();
    let text = manifest.get(bom..).unwrap_or_default();
    let document = Document::parse(text).map_err(|_| ())?;
    let Some((key, item)) = document.as_table().get_key_value("private") else { return Ok(None) };
    let Some(list) = item.as_array() else { return Ok(None) };
    let spans: Vec<Range<usize>> = list.iter().map(|value| value.span().unwrap_or_default()).collect();
    let holds = |value: &Value, name: &str| value.as_str().is_some_and(|text| normalize(text) == name);
    let names: HashSet<&str> = names.iter().copied().collect();
    let is_one = |value: &Value| value.as_str().is_some_and(|text| names.contains(&*normalize(text)));
    let found: Vec<usize> = list.iter().enumerate().filter(|(_, value)| is_one(value)).map(|(at, _)| at).collect();
    if found.is_empty() {
        return Ok(None);
    }
    let what = match what {
        // The new name is there already: the old one goes.
        Becomes::Named(new) if list.iter().any(|value| holds(value, new)) => Becomes::Nothing,
        Becomes::Beside(new) if list.iter().any(|value| holds(value, new)) => return Ok(None),
        what => what,
    };
    let mut after = text.to_owned();
    match what {
        Becomes::Nothing if found.len() == list.len() => {
            let (Some(key), Some(end)) = (key.span(), list.span().map(|span| span.end)) else { return Ok(None) };
            after.replace_range(line_start(text, key.start)..line_end(text, end), "");
        }
        // From the last one, so that the places of the others stay.
        _ => {
            for at in found.into_iter().rev() {
                let Some(span) = spans.get(at).cloned() else { continue };
                let quote = if after.get(span.start..).is_some_and(|text| text.starts_with('\'')) { '\'' } else { '"' };
                match what {
                    Becomes::Named(new) => after.replace_range(span, &format!("{quote}{new}{quote}")),
                    Becomes::Beside(new) => {
                        after.insert_str(span.end, &format!(", {quote}{new}{quote}"));
                        break;
                    }
                    Becomes::Nothing => {
                        let before = at.checked_sub(1).and_then(|at| spans.get(at)).map(|span| span.end);
                        let range = range_of(&after, span, before);
                        after.replace_range(range, "");
                    }
                }
            }
        }
    }
    Ok(Some(format!("{}{after}", manifest.get(..bom).unwrap_or_default())))
}

/// What goes with a name of the list: its line when it is alone on it, with the comment after it; else its comma. `before` is the
/// end of the name before it.
pub(super) fn range_of(text: &str, name: Range<usize>, before: Option<usize>) -> Range<usize> {
    let comma = comma_after(text, name.end);
    let end = comma.map_or(name.end, |comma| comma + 1);
    let (start_of_line, end_of_line) = (line_start(text, name.start), line_end(text, end));
    let between = |range: Range<usize>| text.get(range).unwrap_or_default().trim();
    let rest = between(end..end_of_line);
    if between(start_of_line..name.start).is_empty() && !between(name.end..end).contains('\n') && (rest.is_empty() || rest.starts_with('#')) {
        return start_of_line..end_of_line;
    }
    if comma.is_some() {
        let spaces = text.get(end..).unwrap_or_default().bytes().take_while(|byte| matches!(byte, b' ' | b'\t')).count();
        return name.start..end + spaces;
    }
    // The last one of a line: the comma before it, when nothing but spaces stands between.
    match before.and_then(|before| comma_after(text, before)) {
        Some(comma) if comma < name.start && between(comma + 1..name.start).is_empty() => comma..name.end,
        _ => name,
    }
}

/// The comma that follows a value of an array, past spaces, lines and comments.
fn comma_after(text: &str, from: usize) -> Option<usize> {
    let mut comment = false;
    for (at, c) in text.get(from..)?.char_indices() {
        match c {
            '\n' => comment = false,
            _ if comment => {}
            '#' => comment = true,
            ',' => return Some(from + at),
            c if c.is_whitespace() => {}
            _ => return None,
        }
    }
    None
}

pub(super) fn line_start(text: &str, at: usize) -> usize {
    text.get(..at).and_then(|before| before.rfind('\n')).map_or(0, |line| line + 1)
}

/// The start of the next line, or the end of the text.
pub(super) fn line_end(text: &str, at: usize) -> usize {
    text.get(at..).and_then(|after| after.find('\n')).map_or(text.len(), |line| at + line + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn becomes(manifest: &str, what: Becomes<'_>) -> String {
        written(manifest, &["f"], what).unwrap().unwrap()
    }

    /// Worked out by hand from commands.md 9.12: the name alone changes, the comments and the order stay.
    #[test]
    fn a_name_is_renamed_where_it_is() {
        let manifest = "# ours\nname = \"meas\"\nprivate = [\n  'g', # one\n  'f', # two\n]\n\n[mask]\nband = \"F\"\n";
        assert_eq!(becomes(manifest, Becomes::Named("h")), manifest.replace("'f'", "'h'"));
        assert_eq!(becomes("\u{feff}private = [\"f\"]\r\n", Becomes::Named("h")), "\u{feff}private = [\"h\"]\r\n");
        assert_eq!(becomes("private = [\"f\", \"h\"]\n", Becomes::Named("h")), "private = [\"h\"]\n", "it is there already");
        assert_eq!(becomes("private = [\"f\"]\n", Becomes::Beside("h")), "private = [\"f\", \"h\"]\n");
    }

    #[test]
    fn a_name_goes_with_its_comma_or_its_line_and_the_key_with_its_last_name() {
        for (before, after) in [
            ("private = [\"f\", \"g\"]\n", "private = [\"g\"]\n"),
            ("private = [\"g\", \"f\"]\n", "private = [\"g\"]\n"),
            ("private = [\"g\", \"f\", \"h\"]\n", "private = [\"g\", \"h\"]\n"),
            ("private = [\"g\", \"f\", \"f\"]\n", "private = [\"g\"]\n"),
            ("private = [\n  \"f\", # two\n  \"g\", # one\n]\n", "private = [\n  \"g\", # one\n]\n"),
            ("private = [\n  \"g\", # one\n  \"f\" # two\n]\n", "private = [\n  \"g\", # one\n]\n"),
            ("private = [\r\n  \"g\",\r\n  \"f\"\r\n]\r\n", "private = [\r\n  \"g\",\r\n]\r\n"),
            ("name = \"m\"\n# kept\nprivate = [\"f\"] # gone\nversion = \"1.0.0\"\n", "name = \"m\"\n# kept\nversion = \"1.0.0\"\n"),
            ("private = [\n  \"f\",\n]", ""),
        ] {
            let now = becomes(before, Becomes::Nothing);
            assert_eq!(now, after, "{before}");
            assert!(Document::parse(now.as_str()).is_ok(), "{now}");
        }
    }

    #[test]
    fn several_names_go_at_once() {
        let several = |manifest: &str, names: &[&str]| written(manifest, names, Becomes::Nothing).unwrap().unwrap();
        assert_eq!(several("private = [\"f\", \"g\", \"h\", \"i\"]\n", &["g", "h"]), "private = [\"f\", \"i\"]\n");
        assert_eq!(several("private = [\"f\", \"g\", \"h\"]\n", &["h", "g"]), "private = [\"f\"]\n");
        assert_eq!(several("version = \"1.0.0\"\nprivate = [\n  \"f\",\n  \"g\",\n]\n", &["f", "g", "x"]), "version = \"1.0.0\"\n");
    }

    /// Worked out by hand from commands.md 6.7: the name joins the list as the list is written, and nothing else changes.
    #[test]
    fn a_name_joins_the_list_as_it_is_written() {
        for (before, after) in [
            ("", "private = [\"f\"]\n"),
            ("name = \"m\"\n\n[mask]\n", "name = \"m\"\nprivate = [\"f\"]\n\n[mask]\n"),
            ("private = []\n", "private = [\"f\"]\n"),
            ("private = ['g'] # ours\n", "private = ['g', 'f'] # ours\n"),
            ("private = [\"g\",]\n", "private = [\"g\", \"f\",]\n"),
            ("private = [\n  \"g\", # one\n]\n", "private = [\n  \"g\", # one\n  \"f\",\n]\n"),
            ("private = [\r\n  \"g\" # one\r\n]\r\n", "private = [\r\n  \"g\", # one\r\n  \"f\"\r\n]\r\n"),
            ("private = [\n  \"g\"]\n", "private = [\n  \"g\", \"f\"]\n"),
            ("private = [\"g\", \"f\"]\n", "private = [\"g\", \"f\"]\n"),
        ] {
            let now = listed(before, "f", true).unwrap();
            assert_eq!(now, after, "{before}");
            assert!(Document::parse(now.as_str()).is_ok(), "{now}");
        }
        assert!(listed("private = \"g\"\n", "f", true).is_err());
        assert!(listed("private = [", "f", true).is_err() && listed("private = [", "f", false).is_err());
    }

    #[test]
    fn a_list_without_the_name_stays_and_a_text_that_is_not_toml_is_refused() {
        for manifest in ["", "name = \"f\"\n", "private = [\"g\"]\n", "private = \"f\"\n", "[tool.x]\nprivate = [\"f\"]\n"] {
            assert_eq!(written(manifest, &["f"], Becomes::Nothing), Ok(None), "{manifest}");
        }
        assert_eq!(written("private = [\"f\"\nname = ", &["f"], Becomes::Nothing), Err(()));
    }
}
