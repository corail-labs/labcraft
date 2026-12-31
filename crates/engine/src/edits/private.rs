//! The list `private` of the manifest of a library (spec 4.4) kept right by `function.rename`, `type.rename` and `file.delete`, in
//! their step (commands.md 9.12). The text of the manifest changes at the name alone: the rest stays, byte for byte.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use labcraft_graph::Decl;
use labcraft_types::normalize;
use toml_edit::{Document, Value};

use super::bytes_now;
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
    change(session, manifest, "file", &name, what)
}

/// What the manifest becomes when the file `shown` goes: nothing when its list does not hold what the file declares, or when
/// another file declares it too.
pub(crate) fn deleted(session: &mut Session, shown: &str) -> Result<Option<Change>, CommandError> {
    let Some(manifest) = manifest_of(session, shown, "path")? else { return Ok(None) };
    match declared(session, shown)? {
        (name, true) => change(session, manifest, "path", &name, Becomes::Nothing),
        _ => Ok(None),
    }
}

/// The manifest of the library of a file, as it is now.
struct Manifest {
    path: PathBuf,
    shown: String,
    bytes: Vec<u8>,
}

/// That of the library of the program file `shown`; none when it surely has no list `private`, which costs no check of the project.
fn manifest_of(session: &Session, shown: &str, parameter: &str) -> Result<Option<Manifest>, CommandError> {
    if !shown.ends_with(".lcf") && !shown.ends_with(".lct") {
        return Ok(None);
    }
    let folder = shown.rsplit_once('/').map_or("", |(folder, _)| folder);
    // A manifest that a link leads out of the project is not read by the check either: nothing is private.
    let given = labcraft_check::manifest::shown(folder);
    let Ok((path, shown, _)) = paths::in_project(&*session.ws, &session.root, &given, parameter, Wanted::Manifest) else { return Ok(None) };
    let unread = |error: CommandError| CommandError::of(error.code, parameter, format!("`{shown}`: {}", error.message));
    let Some(bytes) = bytes_now(session, &path).map_err(unread)? else { return Ok(None) };
    let text = String::from_utf8_lossy(&bytes);
    let without = Document::parse(text.trim_start_matches('\u{feff}')).is_ok_and(|read| read.get("private").is_none());
    Ok((!without).then_some(Manifest { path, shown, bytes }))
}

/// The name that a program file declares, or may declare when it does not read (R-22), and whether no other file of its library
/// does or may.
fn declared(session: &mut Session, shown: &str) -> Result<(String, bool), CommandError> {
    let file = shown.rsplit_once('/').map_or(shown, |(_, file)| file);
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let root = session.root.clone();
    session.checked(&root)?;
    let kept = session.kept_root().ok_or_else(|| CommandError::internal("the check of the root is not kept"))?;
    let declares = |shown: &str| {
        let found = kept.checked.checked.iter().find_map(|(checked, names)| Some((checked.files.iter().find(|file| file.shown == shown)?, names)));
        found.map(|(file, names)| names.resolve(name_of(&file.file.decl)).to_owned())
    };
    let name = declares(shown).unwrap_or_else(|| normalize(stem).into_owned());
    let folder = shown.strip_suffix(file).unwrap_or_default();
    let beside = |other: &str| other != shown && other.strip_prefix(folder).is_some_and(|rest| !rest.contains('/'));
    let another = kept
        .checked
        .checked
        .iter()
        .any(|(checked, names)| checked.files.iter().any(|file| beside(&file.shown) && names.resolve(name_of(&file.file.decl)) == name));
    // A file of that name that does not read may declare it.
    let may = ["lcf", "lct"].into_iter().map(|extension| format!("{folder}{name}.{extension}")).any(|other| {
        let path = session.root.join(&other);
        other != shown && declares(&other).is_none() && session.ws.metadata(&path).is_ok() && crate::external::same_name(session, &path)
    });
    Ok((name, !another && !may))
}

fn name_of(decl: &Decl) -> labcraft_types::Name {
    match decl {
        Decl::Function(function) => function.name,
        Decl::Extern(function) => function.name,
        Decl::Type(declared) => declared.name,
    }
}

/// What a name of the list becomes.
#[derive(Clone, Copy)]
enum Becomes<'a> {
    Named(&'a str),
    /// It stays, and this one joins it.
    Beside(&'a str),
    Nothing,
}

fn change(session: &Session, manifest: Manifest, parameter: &str, name: &str, what: Becomes<'_>) -> Result<Option<Change>, CommandError> {
    let Manifest { path, shown, bytes } = manifest;
    let refused = |why: &str| {
        let message = format!("`{shown}` {why}: its list `private` may hold `{}`, and cannot follow. Nothing is written", labcraft_edit::cut(name));
        CommandError::of("file.unparsed", parameter, message)
    };
    let text = match std::str::from_utf8(&bytes) {
        Ok(text) => text,
        Err(_) if labcraft_edit::writes_name(&String::from_utf8_lossy(&bytes), name) => return Err(refused("is not UTF-8")),
        Err(_) => return Ok(None),
    };
    let after = match written(text, name, what) {
        Ok(None) => return Ok(None),
        Ok(Some(after)) => after,
        // A manifest that does not write the name has nothing to follow it.
        Err(()) if labcraft_edit::writes_name(text, name) => return Err(refused("is not TOML")),
        Err(()) => return Ok(None),
    };
    if after.len() as u64 > session.config.limits.max_file_size {
        return Err(CommandError::of("file.too_large", parameter, format!("`{shown}` would be over the limit of `--max-file-size`")));
    }
    let after = (!after.trim_start_matches('\u{feff}').trim().is_empty()).then(|| Arc::from(after.into_bytes()));
    Ok(Some(Change { path, shown, before: Some(Arc::from(bytes)), after }))
}

/// The manifest with its list changed: `None` when it does not hold the name, and an error when it is not TOML.
fn written(manifest: &str, name: &str, what: Becomes<'_>) -> Result<Option<String>, ()> {
    // A byte order mark is kept as written.
    let bom = manifest.len() - manifest.trim_start_matches('\u{feff}').len();
    let text = manifest.get(bom..).unwrap_or_default();
    let document = Document::parse(text).map_err(|_| ())?;
    let Some((key, item)) = document.as_table().get_key_value("private") else { return Ok(None) };
    let Some(list) = item.as_array() else { return Ok(None) };
    let spans: Vec<Range<usize>> = list.iter().map(|value| value.span().unwrap_or_default()).collect();
    let holds = |value: &Value, name: &str| value.as_str().is_some_and(|text| normalize(text) == name);
    let found: Vec<usize> = list.iter().enumerate().filter(|(_, value)| holds(value, name)).map(|(at, _)| at).collect();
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
fn range_of(text: &str, name: Range<usize>, before: Option<usize>) -> Range<usize> {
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

fn line_start(text: &str, at: usize) -> usize {
    text.get(..at).and_then(|before| before.rfind('\n')).map_or(0, |line| line + 1)
}

/// The start of the next line, or the end of the text.
fn line_end(text: &str, at: usize) -> usize {
    text.get(at..).and_then(|after| after.find('\n')).map_or(text.len(), |line| at + line + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn becomes(manifest: &str, what: Becomes<'_>) -> String {
        written(manifest, "f", what).unwrap().unwrap()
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
    fn a_list_without_the_name_stays_and_a_text_that_is_not_toml_is_refused() {
        for manifest in ["", "name = \"f\"\n", "private = [\"g\"]\n", "private = \"f\"\n", "[tool.x]\nprivate = [\"f\"]\n"] {
            assert_eq!(written(manifest, "f", Becomes::Nothing), Ok(None), "{manifest}");
        }
        assert_eq!(written("private = [\"f\"\nname = ", "f", Becomes::Nothing), Err(()));
    }
}
