//! The manifest `labcraft.toml` of a library, as the commands that write it read it (commands.md 6.7 and 9.12), and
//! `library.set_manifest`, `library.set_private` and `library.set_mask` around what each changes. A key at the head of a manifest changes in
//! its text at its place alone: the rest stays, byte for byte.

use std::borrow::Cow;
use std::path::PathBuf;
use std::sync::Arc;

use serde_json::{Map, Value};
use toml_edit::Document;

use super::private::{self, line_end, line_start};
use super::{bytes_now, judge_revisions_of, record, result, write_changes};
use crate::error::CommandError;
use crate::history::{Author, Change};
use crate::params::Params;
use crate::paths::{self, Wanted};
use crate::registry::Command;
use crate::session::Session;

/// The keys that a command writes at the head of a manifest, in the order of spec 4.2: a new one goes after those before it.
const ORDER: [&str; 6] = ["name", "version", "description", "license", "private", "copied_from"];

/// The manifest of a library, as it is now: no bytes when there is none.
pub(super) struct Manifest {
    path: PathBuf,
    shown: String,
    bytes: Option<Vec<u8>>,
    /// The parameter of the command that its errors name.
    parameter: &'static str,
}

impl Manifest {
    /// One that a command read by itself.
    pub(super) fn read(path: PathBuf, shown: String, bytes: Vec<u8>, parameter: &'static str) -> Manifest {
        Manifest { path, shown, bytes: Some(bytes), parameter }
    }

    /// That of the library in `folder`, a folder of the project as commands show it. The manifest itself goes through the rules of
    /// paths: a link that leads out of the project is refused (commands.md 2).
    pub(super) fn of(session: &Session, folder: &str) -> Result<Manifest, CommandError> {
        Manifest::about(session, folder, "folder")
    }

    /// [`Manifest::of`], for a command whose `parameter` its errors name.
    pub(super) fn about(session: &Session, folder: &str, parameter: &'static str) -> Result<Manifest, CommandError> {
        let given = labcraft_check::manifest::shown(folder);
        let (path, shown, _) = paths::in_project(&*session.ws, &session.root, &given, parameter, Wanted::Manifest)?;
        let bytes = bytes_now(session, &path)?;
        if bytes.is_none() {
            crate::files::refuse_case_twin(session, &path, &shown, parameter, None)?;
        }
        Ok(Manifest { path, shown, bytes, parameter })
    }

    /// Those of the project that read as text, each with its folder: `check` reads nothing of the others.
    pub(super) fn of_the_project(session: &Session, parameter: &'static str) -> Vec<(PathBuf, Manifest)> {
        let root = &session.root;
        let walked = crate::walk::walk(&*session.ws, std::slice::from_ref(root), Some(root), &session.config.limits);
        let read = walked.manifests.into_iter().filter_map(|folder| {
            let shown = folder.strip_prefix(root).map(crate::walk::slashed).unwrap_or_default();
            let manifest = Manifest::about(session, &shown, parameter).ok().filter(|manifest| manifest.text().is_ok())?;
            Some((folder, manifest))
        });
        read.collect()
    }

    /// Its bytes as text, whatever they are.
    pub(super) fn lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(self.bytes.as_deref().unwrap_or_default())
    }

    pub(super) fn exists(&self) -> bool {
        self.bytes.is_some()
    }

    /// Its text, empty when there is none, without its byte order mark.
    pub(super) fn text(&self) -> Result<&str, CommandError> {
        let text = std::str::from_utf8(self.bytes.as_deref().unwrap_or_default()).map_err(|_| self.refused("is not UTF-8, and cannot be written"))?;
        Ok(text.trim_start_matches('\u{feff}'))
    }

    /// The error of a manifest that cannot take a change, `why` after its name.
    pub(super) fn refused(&self, why: &str) -> CommandError {
        CommandError::of("file.unparsed", self.parameter, format!("`{}` {why}", self.shown))
    }

    /// What it becomes with this text: nothing when that is its text, or when there is none to make. One left empty goes. A byte
    /// order mark is kept.
    pub(super) fn becomes(self, session: &Session, after: String) -> Result<Option<Change>, CommandError> {
        let empty = after.trim().is_empty();
        if self.bytes.is_none() && empty || self.bytes.is_some() && self.text()? == after {
            return Ok(None);
        }
        let bom = self.bytes.as_deref().is_some_and(|bytes| bytes.starts_with("\u{feff}".as_bytes()));
        let after = if bom { format!("\u{feff}{after}") } else { after };
        if after.len() as u64 > session.config.limits.max_file_size {
            return Err(CommandError::of("file.too_large", self.parameter, format!("`{}` would be over the limit of `--max-file-size`", self.shown)));
        }
        let after = (!empty).then(|| Arc::from(after.into_bytes()));
        Ok(Some(Change { path: self.path, shown: self.shown, before: self.bytes.map(Arc::from), after }))
    }
}

/// What a command does to one key: `None` leaves it, `Some(None)` removes it, `Some(Some(text))` writes it.
pub(super) type Field = Option<Option<String>>;

/// A parameter that is a text, or `null` to remove the key.
pub(super) fn field(params: &Params, key: &str) -> Result<Field, CommandError> {
    match params.get(key) {
        None if params.is_null(key) => Ok(Some(None)),
        None => Ok(None),
        Some(Value::String(text)) => Ok(Some(Some(text.clone()))),
        Some(_) => Err(CommandError::of("params.invalid", key, format!("`{key}` is a text, or `null`"))),
    }
}

/// The end of a line, as the manifest writes them.
pub(super) fn line_ending(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// A text as TOML writes it.
pub(super) fn quoted(text: &str) -> String {
    toml_edit::Value::from(text).to_string()
}

/// The text of a manifest with `key`, one of [`ORDER`], given this TOML value, or removed with its line; `Err` says why it cannot be, after the
/// name of the manifest.
pub(super) fn with_key(text: &str, key: &str, value: Option<&str>) -> Result<String, String> {
    let document = parsed(text)?;
    let table = document.as_table();
    let place = |key: &str| {
        let (key, item) = table.get_key_value(key)?;
        Some((key.span()?, item.as_value()?.span()?))
    };
    let mut after = text.to_owned();
    if table.contains_key(key) {
        let Some((at, held)) = place(key) else { return Err(format!("has a table `{key}` where a value goes: change it in the text first")) };
        match value {
            Some(value) => after.replace_range(held, value),
            None => after.replace_range(line_start(text, at.start)..line_end(text, held.end), ""),
        }
        return Ok(after);
    }
    let Some(value) = value else { return Ok(after) };
    let line = line_ending(text);
    let before = ORDER.iter().take_while(|other| **other != key).filter_map(|other| place(other)).last();
    let next = || ORDER.iter().skip_while(|other| **other != key).find_map(|other| place(other));
    // After the keys that come before it, else before the one that comes next, else after the last key at the head, else first.
    let last = || table.iter().filter_map(|(key, _)| place(key)).max_by_key(|(_, held)| held.end);
    if before.is_none()
        && let Some((at, _)) = next()
    {
        after.insert_str(line_start(text, at.start), &format!("{key} = {value}{line}"));
        return Ok(after);
    }
    match before.or_else(last) {
        Some((_, held)) => {
            let at = line_end(text, held.end);
            let own_line = if text.get(..at).is_some_and(|text| text.ends_with('\n')) { "" } else { line };
            after.insert_str(at, &format!("{own_line}{key} = {value}{line}"));
        }
        None => {
            let space = if text.trim().is_empty() { "" } else { line };
            after.insert_str(0, &format!("{key} = {value}{line}{space}"));
        }
    }
    Ok(after)
}

/// Whether a manifest gives `key` at its head; `Err` as [`with_key`].
pub(super) fn has_key(text: &str, key: &str) -> Result<bool, String> {
    Ok(parsed(text)?.contains_key(key))
}

fn parsed(text: &str) -> Result<Document<&str>, String> {
    Document::parse(text).map_err(|_| "is not TOML, and cannot be written".to_owned())
}

/// The folder that a command of a manifest names, and its manifest, `expected_revision` judged.
pub(super) fn open(session: &Session, params: &Params) -> Result<(String, Manifest), CommandError> {
    judge_revisions_of(session, params, true)?;
    let (_, folder) = paths::existing_in_project(&*session.ws, &session.root, params.text("folder")?, "folder", Wanted::Folder)?;
    let manifest = Manifest::of(session, &folder)?;
    Ok((folder, manifest))
}

/// `library.set_manifest`.
pub(crate) fn set_manifest(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    let fields = ["version", "description", "license"].map(|key| (key, field(params, key)));
    let (folder, manifest) = open(session, params)?;
    let mut text = manifest.text()?.to_owned();
    let mut writes = false;
    for (key, given) in fields {
        let Some(given) = given? else { continue };
        if let Some(version) = given.as_deref().filter(|version| key == "version" && !labcraft_check::manifest::three_numbers(version)) {
            let message = format!("`{}` is no version: three numbers, `1.2.0`", labcraft_edit::cut(version));
            return Err(CommandError::of("params.invalid", key, message));
        }
        writes |= given.is_some();
        text = with_key(&text, key, given.as_deref().map(quoted).as_deref()).map_err(|why| manifest.refused(&why))?;
    }
    // The name of a new manifest, but at the root, where it would make a library of the project (spec 4.2), and where a `use` of its files
    // would then find the library itself in the place of another.
    let name = folder.rsplit('/').next().unwrap_or_default();
    if writes && !manifest.exists() && folder != "." && !super::library::names_another(session, &folder)? {
        text = with_key(&text, "name", Some(&quoted(&labcraft_types::normalize(name)))).map_err(|why| manifest.refused(&why))?;
    }
    let change = manifest.becomes(session, text)?;
    finish(session, author, command, change)
}

/// `library.set_private`.
pub(crate) fn set_private(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    let (folder, manifest) = open(session, params)?;
    let name = labcraft_types::normalize(params.text("name")?).into_owned();
    let private = params.bool("private");
    if private && !private::has(session, &folder, &name)? {
        let message = format!("the library of `{folder}` has no function and no type `{}`", labcraft_edit::cut(&name));
        return Err(CommandError::of("params.invalid", "name", message));
    }
    let text = private::listed(manifest.text()?, &name, private).map_err(|why| manifest.refused(&why))?;
    let change = manifest.becomes(session, text)?;
    finish(session, author, command, change)
}

/// Writes the manifest that a command changed, as one step.
pub(super) fn finish(session: &mut Session, author: &Author, command: &Command, change: Option<Change>) -> Result<Value, CommandError> {
    finish_saying(session, author, command, change, Map::new())
}

/// [`finish`], with what the result says beside its files.
pub(super) fn finish_saying(
    session: &mut Session,
    author: &Author,
    command: &Command,
    change: Option<Change>,
    extra: Map<String, Value>,
) -> Result<Value, CommandError> {
    let before = session.root_check_document()?;
    let changes: Vec<Change> = change.into_iter().collect();
    write_changes(session, &changes, false)?;
    let step = record(session, author, command.label.to_owned(), changes.clone());
    result(session, step, &changes, false, &before, extra)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Worked out by hand from commands.md 6.7: the key alone changes, and the comments, the order and the ends of lines stay.
    #[test]
    fn a_key_changes_at_its_place() {
        let manifest = "# ours\nname = 'meas' # the bench\nversion = 12\n\n[mask]\nband = \"M\"\n";
        assert_eq!(with_key(manifest, "version", Some("\"1.2.0\"")).unwrap(), manifest.replace("12", "\"1.2.0\""));
        assert_eq!(with_key(manifest, "version", None).unwrap(), manifest.replace("version = 12\n", ""));
        assert_eq!(with_key(manifest, "license", None).unwrap(), manifest);
        assert_eq!(with_key(manifest, "license", Some("\"MIT\"")).unwrap(), manifest.replace("12\n", "12\nlicense = \"MIT\"\n"));
    }

    #[test]
    fn a_new_key_goes_after_those_before_it() {
        for (before, key, after) in [
            ("", "version", "version = 1\n"),
            ("name = \"m\"", "version", "name = \"m\"\nversion = 1\n"),
            ("name = \"m\"\r\nlicense = \"MIT\"\r\n", "description", "name = \"m\"\r\ndescription = 1\r\nlicense = \"MIT\"\r\n"),
            ("private = [\n  \"f\",\n] # ours\n[mask]\n", "version", "version = 1\nprivate = [\n  \"f\",\n] # ours\n[mask]\n"),
            ("# ours\nversion = 2\n", "name", "# ours\nname = 1\nversion = 2\n"),
            ("categories = [\"a\"] # ours\n[mask]\n", "version", "categories = [\"a\"] # ours\nversion = 1\n[mask]\n"),
            ("# the mask\n[mask]\nband = \"M\"\n", "version", "version = 1\n\n# the mask\n[mask]\nband = \"M\"\n"),
            ("mask.band = \"M\"\n", "version", "version = 1\n\nmask.band = \"M\"\n"),
        ] {
            let now = with_key(before, key, Some("1")).unwrap();
            assert_eq!(now, after, "{before}");
            assert!(Document::parse(now.as_str()).is_ok(), "{now}");
        }
    }

    #[test]
    fn a_text_that_is_not_toml_or_a_table_in_the_place_of_a_value_is_refused() {
        assert!(with_key("name = ", "version", Some("1")).is_err());
        assert!(with_key("[version]\nmajor = 1\n", "version", Some("1")).is_err());
        assert!(with_key("version.major = 1\n", "version", None).is_err());
    }
}
