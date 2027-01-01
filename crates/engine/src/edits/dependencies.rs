//! The table `dependencies` of a manifest (spec 4.3) as text: an entry joins it, leaves it or gets another path, and the rest stays as
//! written, byte for byte. Each way of writing the table is followed: `[dependencies]`, `[dependencies.meas]`, `dependencies.meas = …`
//! and `dependencies = { … }`.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::path::Path;

use labcraft_check::manifest::Manifest as Says;
use labcraft_types::normalize;
use toml_edit::{Document, Item, Key, TableLike, Value};

use super::manifest::{line_ending, quoted};
use super::private::{line_end, line_start, range_of};

const KEY: &str = "dependencies";

fn parsed(text: &str) -> Result<Document<&str>, String> {
    Document::parse(text).map_err(|_| "is not TOML, and cannot be written".to_owned())
}

/// Why a table written in a way that no command follows is left alone.
fn laid_out(name: &str) -> String {
    format!("writes the entry `{}` of `dependencies` in a way that no command follows: change it in the text", labcraft_edit::cut(name))
}

/// The table, `None` when the manifest has none; an error when it is something else.
fn table<'d>(document: &'d Document<&str>) -> Result<Option<(&'d Key, &'d Item, &'d dyn TableLike)>, String> {
    let Some((key, item)) = document.as_table().get_key_value(KEY) else { return Ok(None) };
    let list = item.as_table_like().ok_or("has a `dependencies` that is not a table: change it in the text first")?;
    Ok(Some((key, item, list)))
}

/// The entry of this name, normalized (R-20), as the table writes it.
fn entry<'d>(table: &'d dyn TableLike, name: &str) -> Option<(&'d Key, &'d Item)> {
    let written = table.iter().map(|(key, _)| key).find(|key| normalize(key) == name)?;
    table.get_key_value(written)
}

/// A name as a key of TOML.
fn key(name: &str) -> String {
    Key::new(name).to_string()
}

/// Where what an entry holds ends, when it is a value or dotted keys: `None` for a table with a header of its own.
fn end_of(item: &Item) -> Option<usize> {
    match item {
        Item::Value(value) => value.span().map(|span| span.end),
        Item::Table(table) if table.is_dotted() => table.iter().filter_map(|(_, item)| end_of(item)).max(),
        _ => None,
    }
}

/// The lines that an entry takes: that of its value, or those of its header and of each key under it. `None` when one has no place.
fn lines_of(text: &str, key: &Key, item: &Item, lines: &mut Vec<Range<usize>>) -> Option<()> {
    let mut line = |from: usize, to: usize| lines.push(line_start(text, from)..line_end(text, to));
    match item {
        Item::Value(value) => line(key.span()?.start, value.span()?.end),
        Item::Table(table) => {
            if !table.is_dotted() && !table.is_implicit() {
                let start = table.span()?.start;
                line(start, start);
            }
            for (name, _) in table.iter() {
                let (key, item) = table.get_key_value(name)?;
                lines_of(text, key, item, lines)?;
            }
        }
        _ => return None,
    }
    Some(())
}

/// The manifest, once changed, reads as meant: each of these entries has this path, or is there no more.
fn judged(after: String, meant: &BTreeMap<&str, Option<&str>>) -> Result<String, String> {
    let of_first = || laid_out(meant.keys().next().copied().unwrap_or_default());
    let (says, _) = Says::read(&after).map_err(|_| of_first())?;
    let mut found: BTreeMap<&str, Vec<Option<&str>>> = BTreeMap::new();
    for entry in says.dependencies.iter().filter(|entry| meant.contains_key(entry.name.as_str())) {
        found.entry(&entry.name).or_default().push(entry.path.as_deref().ok());
    }
    let wrong = meant.iter().find(|(name, path)| match (path, found.get(**name).map(Vec::as_slice)) {
        (None, None) => false,
        (Some(path), Some([Some(written)])) => written != path,
        _ => true,
    });
    match wrong {
        Some((name, _)) => Err(laid_out(name)),
        None => Ok(after),
    }
}

/// The manifest with an entry more: `name = { path = "…" }`, after the others.
pub(super) fn with_entry(text: &str, name: &str, path: &str) -> Result<String, String> {
    let document = parsed(text)?;
    let line = line_ending(text);
    let entry = format!("{} = {{ path = {} }}", key(name), quoted(path));
    let mut after = text.to_owned();
    // A line after the one where `at` is, which may be the last and have no end.
    let add_line = |after: &mut String, at: usize, added: &str| {
        let at = line_end(text, at);
        let own_line = if text.get(..at).is_some_and(|before| before.ends_with('\n')) { "" } else { line };
        after.insert_str(at, &format!("{own_line}{added}{line}"));
    };
    match table(&document)? {
        Some((_, Item::Value(Value::InlineTable(list)), _)) => {
            let last = list.iter().filter_map(|(_, value)| value.span()).map(|span| span.end).max();
            let start = list.span().ok_or_else(|| laid_out(name))?.start;
            match last {
                Some(last) => after.insert_str(last, &format!(", {entry}")),
                None if list.is_empty() => after.insert_str(start + 1, &format!(" {entry} ")),
                None => return Err(laid_out(name)),
            }
        }
        Some((_, Item::Table(list), _)) if list.is_dotted() => {
            let last = list.iter().filter_map(|(_, item)| end_of(item)).max().ok_or_else(|| laid_out(name))?;
            add_line(&mut after, last, &format!("{KEY}.{entry}"));
        }
        Some((_, Item::Table(list), _)) if !list.is_implicit() => {
            let header = list.span().ok_or_else(|| laid_out(name))?.start;
            let last = list.iter().filter_map(|(_, item)| end_of(item)).max();
            add_line(&mut after, last.unwrap_or(header), &entry);
        }
        // None yet, or only tables with headers of their own, which `[dependencies]` can follow.
        _ => {
            let space = if text.trim().is_empty() {
                ""
            } else if text.ends_with('\n') {
                line
            } else if line == "\n" {
                "\n\n"
            } else {
                "\r\n\r\n"
            };
            after.push_str(&format!("{space}[{KEY}]{line}{entry}{line}"));
        }
    }
    judged(after, &BTreeMap::from([(name, Some(path))]))
}

/// The manifest without these entries, which take their lines with them, and the table with the last one. The comments above them stay.
pub(super) fn without_entries(text: &str, names: &BTreeSet<&str>) -> Result<String, String> {
    let document = parsed(text)?;
    let Some((table_key, item, list)) = table(&document)? else { return Ok(text.to_owned()) };
    let entries: Vec<(&Key, &Item)> = list.iter().filter_map(|(key, _)| list.get_key_value(key)).collect();
    let goes = |key: &Key| names.contains(&*normalize(key.get()));
    let Some((first, _)) = entries.iter().find(|(key, _)| goes(key)) else { return Ok(text.to_owned()) };
    let unknown = || laid_out(first.get());
    let all = entries.iter().all(|(key, _)| goes(key));
    let mut after = text.to_owned();
    if let (Item::Value(_), false) = (item, all) {
        let places = entries.iter().map(|(key, held)| Some((goes(key), key.span()?.start..held.span()?.end)));
        let mut places: Vec<(bool, Range<usize>)> = places.collect::<Option<_>>().ok_or_else(unknown)?;
        places.sort_by_key(|(_, place)| place.start);
        // From the last one, so that the places of the others stay.
        for at in (0..places.len()).rev() {
            let Some((true, place)) = places.get(at).cloned() else { continue };
            let before = at.checked_sub(1).and_then(|at| places.get(at)).map(|(_, place)| place.end);
            let range = range_of(&after, place, before);
            after.replace_range(range, "");
        }
        return judged(after, &names.iter().map(|name| (*name, None)).collect());
    }
    let mut gone: Vec<Range<usize>> = Vec::new();
    match item {
        Item::Value(_) => lines_of(text, table_key, item, &mut gone).ok_or_else(unknown)?,
        _ => {
            for (key, held) in entries.iter().filter(|(key, _)| goes(key)) {
                lines_of(text, key, held, &mut gone).ok_or_else(unknown)?;
            }
        }
    }
    if let Item::Table(table) = item
        && let Some(header) = table.span().filter(|_| all && !table.is_dotted() && !table.is_implicit())
    {
        let start = line_start(text, header.start);
        // The blank line that sets the table apart goes with it.
        let above = line_start(text, start.saturating_sub(1));
        let is_blank = text.get(above..start).is_some_and(|line| line.trim().is_empty());
        gone.push(if is_blank { above } else { start }..line_end(text, header.start));
    }
    gone.sort_by_key(|range| range.start);
    for range in gone.into_iter().rev() {
        after.replace_range(range, "");
    }
    judged(after, &names.iter().map(|name| (*name, None)).collect())
}

/// The manifest with other paths for these entries; what an entry without a `path` holds is replaced.
pub(super) fn with_paths(text: &str, paths: &BTreeMap<&str, &str>) -> Result<String, String> {
    let document = parsed(text)?;
    let list = table(&document)?.map(|(_, _, list)| list);
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    for (name, path) in paths {
        let Some((_, held)) = list.and_then(|list| entry(list, name)) else {
            return Err(format!("has no entry `{}` in `dependencies`", labcraft_edit::cut(name)));
        };
        let written = held.as_table_like().and_then(|entry| entry.get("path")?.as_value()?.span());
        let (place, value) = match (written, held) {
            (Some(place), _) => (Some(place), quoted(path)),
            (None, Item::Value(value)) => (value.span(), format!("{{ path = {} }}", quoted(path))),
            _ => (None, String::new()),
        };
        changes.push((place.ok_or_else(|| laid_out(name))?, value));
    }
    changes.sort_by_key(|(place, _)| place.start);
    let mut after = text.to_owned();
    for (place, value) in changes.into_iter().rev() {
        after.replace_range(place, &value);
    }
    judged(after, &paths.iter().map(|(name, path)| (*name, Some(*path))).collect())
}

/// [`with_paths`] for one entry.
pub(super) fn with_path(text: &str, name: &str, path: &str) -> Result<String, String> {
    with_paths(text, &BTreeMap::from([(name, path)]))
}

/// The manifest of `place` once the folder `from` is named `new`: the paths of its entries that go through that folder follow.
pub(super) fn with_paths_through(text: &str, place: &Path, from: &Path, new: &str) -> Result<String, String> {
    // `check` reads no entry of one that is not TOML.
    let Ok((says, _)) = Says::read(text) else { return Ok(text.to_owned()) };
    let through = |path: &String| path_through(place, path, from, new);
    let paths: Vec<(&str, String)> =
        says.dependencies.iter().filter_map(|entry| Some((entry.name.as_str(), through(entry.path.as_ref().ok()?)?))).collect();
    if paths.is_empty() {
        return Ok(text.to_owned());
    }
    with_paths(text, &paths.iter().map(|(name, path)| (*name, path.as_str())).collect())
}

/// The path of an entry of the manifest in `place`, once the folder `from` is named `new`: `None` when it does not go through it.
fn path_through(place: &Path, path: &str, from: &Path, new: &str) -> Option<String> {
    let (above, old) = (from.parent()?, normalize(&from.file_name()?.to_string_lossy()).into_owned());
    let mut folder = place.to_path_buf();
    let mut goes_through = false;
    let parts: Vec<&str> = path
        .split('/')
        .map(|part| {
            match part {
                "" | "." => return part,
                ".." => _ = folder.pop(),
                _ if folder == above && normalize(part) == old => {
                    folder = from.to_path_buf();
                    goes_through = true;
                    return new;
                }
                _ => folder.push(part),
            }
            part
        })
        .collect();
    goes_through.then(|| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn without_entry(text: &str, name: &str) -> Result<String, String> {
        without_entries(text, &BTreeSet::from([name]))
    }

    /// Worked out by hand from commands.md 9.12: the entry joins the table as the table is written, and nothing else changes.
    #[test]
    fn an_entry_joins_the_table_as_it_is_written() {
        let meas = "meas = { path = \"../a/meas\" }";
        for (before, after) in [
            ("", format!("[dependencies]\n{meas}\n")),
            ("version = \"0.1.0\"\n", format!("version = \"0.1.0\"\n\n[dependencies]\n{meas}\n")),
            ("version = \"0.1.0\"", format!("version = \"0.1.0\"\n\n[dependencies]\n{meas}\n")),
            ("version = \"0.1.0\"\r\n", format!("version = \"0.1.0\"\r\n\r\n[dependencies]\r\n{meas}\r\n")),
            ("[dependencies]\n", format!("[dependencies]\n{meas}\n")),
            (
                "[dependencies] # ours\ndsp = { path = \"../dsp\" } # filters\n\n[mask]\nband = \"B\"\n",
                format!("[dependencies] # ours\ndsp = {{ path = \"../dsp\" }} # filters\n{meas}\n\n[mask]\nband = \"B\"\n"),
            ),
            ("[dependencies]\ndsp.path = \"../dsp\"", format!("[dependencies]\ndsp.path = \"../dsp\"\n{meas}\n")),
            ("[dependencies.dsp]\npath = \"../dsp\"\n", format!("[dependencies.dsp]\npath = \"../dsp\"\n\n[dependencies]\n{meas}\n")),
            ("[dependencies]\n[dependencies.dsp]\npath = \"../dsp\"\n", format!("[dependencies]\n{meas}\n[dependencies.dsp]\npath = \"../dsp\"\n")),
            (
                "dependencies.dsp = { path = \"../dsp\" }\nversion = \"1.0.0\"\n",
                format!("dependencies.dsp = {{ path = \"../dsp\" }}\ndependencies.{meas}\nversion = \"1.0.0\"\n"),
            ),
            (
                "dependencies = { dsp = { path = \"../dsp\" } } # ours\n",
                format!("dependencies = {{ dsp = {{ path = \"../dsp\" }}, {meas} }} # ours\n"),
            ),
            ("dependencies = {}\n", format!("dependencies = {{ {meas} }}\n")),
        ] {
            assert_eq!(with_entry(before, "meas", "../a/meas").unwrap(), after, "{before}");
        }
        assert!(with_entry("dependencies = [\"visa\"]\n", "meas", "../a/meas").is_err(), "a list of before 0.10.0");
        assert!(with_entry("name = ", "meas", "../a/meas").is_err());
        assert!(with_entry("[dependencies]\nmeas = 1\n", "meas", "../a/meas").is_err(), "twice the same key");
    }

    /// A name that TOML does not take bare, and a path that it escapes.
    #[test]
    fn a_name_and_a_path_are_written_as_toml_reads_them() {
        let after = with_entry("", "caf\u{e9}", "../a \"b\"/caf\u{e9}").unwrap();
        assert!(after.contains("\"caf\u{e9}\" = "), "{after}");
        assert_eq!(without_entry(&after, "caf\u{e9}").unwrap(), "");
        // The key as the system of its author decomposes it.
        assert_eq!(without_entry("[dependencies]\n\"cafe\u{301}\" = { path = \"../x\" }\n", "caf\u{e9}").unwrap(), "");
    }

    #[test]
    fn an_entry_goes_with_its_lines_and_the_table_with_its_last_entry() {
        for (before, after) in [
            ("[dependencies]\nmeas = { path = \"../m\" }\n", ""),
            ("version = \"0.1.0\"\n\n[dependencies]\nmeas = { path = \"../m\" } # ours\n", "version = \"0.1.0\"\n"),
            ("version = \"0.1.0\"\r\n\r\n[dependencies]\r\nmeas = { path = \"../m\" }\r\n", "version = \"0.1.0\"\r\n"),
            (
                "version = \"0.1.0\"\n\n[dependencies]\nmeas = { path = \"../m\" }\n\n[mask]\nband = \"B\"\n",
                "version = \"0.1.0\"\n\n[mask]\nband = \"B\"\n",
            ),
            (
                "[dependencies]\n# the bench\nmeas = { path = \"../m\" }\ndsp = { path = \"../d\" }\n",
                "[dependencies]\n# the bench\ndsp = { path = \"../d\" }\n",
            ),
            ("[dependencies]\ndsp = { path = \"../d\" }\nmeas.path = \"../m\"\n", "[dependencies]\ndsp = { path = \"../d\" }\n"),
            (
                "[dependencies.meas]\npath = \"../m\"\n\n# the filters\n[dependencies.dsp]\npath = \"../d\"\n",
                "\n# the filters\n[dependencies.dsp]\npath = \"../d\"\n",
            ),
            ("dependencies.meas = { path = \"../m\" }\nversion = \"1.0.0\"\n", "version = \"1.0.0\"\n"),
            ("dependencies = { meas = { path = \"../m\" } }\n", ""),
            ("dependencies = { meas = { path = \"../m\" }, dsp = { path = \"../d\" } }\n", "dependencies = { dsp = { path = \"../d\" } }\n"),
            ("dependencies = { dsp = { path = \"../d\" }, meas = { path = \"../m\" } }\n", "dependencies = { dsp = { path = \"../d\" } }\n"),
            ("[dependencies]\nmeas = { git = \"https://example.org\" }\n", ""),
            ("[dependencies]\nmeas = \"0.1.0\"\n", ""),
            ("version = \"1.0.0\"\n", "version = \"1.0.0\"\n"),
        ] {
            assert_eq!(without_entry(before, "meas").unwrap(), after, "{before}");
        }
    }

    #[test]
    fn several_entries_go_at_once() {
        let inline = "dependencies = { a = { path = \"../a\" }, b = { path = \"../b\" }, c = { path = \"../c\" } }\n";
        let several = |text: &str, names: &[&str]| without_entries(text, &names.iter().copied().collect()).unwrap();
        assert_eq!(several(inline, &["b", "c"]), "dependencies = { a = { path = \"../a\" } }\n");
        assert_eq!(several(inline, &["a", "c"]), "dependencies = { b = { path = \"../b\" } }\n");
        assert_eq!(several(inline, &["a", "b", "c"]), "");
        let lines = "[dependencies]\na = { path = \"../a\" }\nb = { path = \"../b\" }\nc.path = \"../c\"\n";
        assert_eq!(several(lines, &["a", "c", "none"]), "[dependencies]\nb = { path = \"../b\" }\n");
        assert_eq!(several(lines, &["a", "b", "c"]), "");
    }

    /// Joined then gone, the manifest is what it was.
    #[test]
    fn an_entry_that_joins_and_goes_leaves_nothing() {
        for before in ["", "version = \"0.1.0\"\n", "a = 1\r\n", "[mask]\nband = \"B\"\n", "[dependencies]\ndsp = { path = \"../d\" }\n"] {
            let joined = with_entry(before, "meas", "../m").unwrap();
            assert_eq!(without_entry(&joined, "meas").unwrap(), before, "{joined}");
        }
    }

    #[test]
    fn a_path_changes_at_its_place() {
        for (before, after) in [
            ("[dependencies]\nmeas = { path = '../m' } # ours\n", "[dependencies]\nmeas = { path = \"../n\" } # ours\n"),
            ("[dependencies.meas]\npath = \"../m\" # ours\n", "[dependencies.meas]\npath = \"../n\" # ours\n"),
            ("[dependencies]\nmeas = { git = \"g\" }\n", "[dependencies]\nmeas = { path = \"../n\" }\n"),
            ("[dependencies]\nmeas = \"0.1.0\"\n", "[dependencies]\nmeas = { path = \"../n\" }\n"),
        ] {
            assert_eq!(with_path(before, "meas", "../n").unwrap(), after, "{before}");
        }
        assert!(with_path("[dependencies]\n", "meas", "../n").is_err());
        assert!(with_path("[dependencies.meas]\ngit = \"g\"\n", "meas", "../n").is_err());
    }

    #[test]
    fn a_path_follows_a_folder_that_it_goes_through() {
        let through = |place: &str, path: &str| path_through(Path::new(place), path, Path::new("/p/libs/meas"), "volts");
        assert_eq!(through("/p", "libs/meas").as_deref(), Some("libs/volts"));
        assert_eq!(through("/p", "./libs/meas/raw").as_deref(), Some("./libs/volts/raw"));
        assert_eq!(through("/p/libs/meas", "../meas/raw").as_deref(), Some("../volts/raw"));
        assert_eq!(through("/p/other", "../libs/meas/../dsp").as_deref(), Some("../libs/volts/../dsp"));
        for path in ["meas", "../libs/meas", "libs", "libs/other/meas", "../meas"] {
            assert_eq!(through("/p", path), None, "{path}");
        }
    }
}
