//! The store of the user's settings on this computer (`docs/commands.md`, 9.7): `settings.toml`, in the folder that
//! `craft-settings` gives LabCraft, beside the `config.toml` of the window. The window, the command line and the MCP
//! server read and write it through here, so that each writes only the keys it changes and keeps the rest of the file.

use std::path::PathBuf;

use craft_settings::paths::{Location, Portable, Probe, resolve};
use labcraft_engine::CommandError;
use serde_json::{Map, Value};

/// The name of the file.
pub const FILE: &str = "settings.toml";

/// The most it holds *(proposed)*.
const MAX: u64 = 1 << 20;

/// Where it is; none when the folder is isolated (`LABCRAFT_CONFIG_DIR` empty) or in memory.
pub fn path() -> Option<PathBuf> {
    resolve("labcraft", &Portable::DEFAULT, &Location::Auto, &Probe::default()).dir.map(|dir| dir.join(FILE))
}

/// The keys it holds, and what is wrong with it, if anything: a file that does not read gives no key.
pub fn read() -> (Map<String, Value>, Option<String>) {
    let Some(path) = path() else { return (Map::new(), None) };
    let text = match std::fs::metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return (Map::new(), None),
        Err(error) => return (Map::new(), Some(format!("`{}` cannot be read: {error}", path.display()))),
        Ok(metadata) if metadata.len() > MAX => return (Map::new(), Some(format!("`{}` holds over {MAX} bytes", path.display()))),
        Ok(_) => match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(error) => return (Map::new(), Some(format!("`{}` cannot be read: {error}", path.display()))),
        },
    };
    match labcraft_engine::settings::read_keys(&text) {
        Ok(keys) => (keys, None),
        Err(why) => (Map::new(), Some(format!("`{}` does not read as TOML ({why}): its settings are not used", path.display()))),
    }
}

/// The keys of a file read again, `file`, with what the window changed meanwhile, from `before` to `after`: the file wins
/// for every other key, and for every other entry of a key that is a table (`ai.policies`).
pub fn merged(file: &Map<String, Value>, before: &Map<String, Value>, after: &Map<String, Value>) -> Map<String, Value> {
    let mut keys = file.clone();
    for (key, value) in after {
        if before.get(key) != Some(value) {
            let none = Map::new();
            let entries = |keys: &Map<String, Value>| keys.get(key).and_then(Value::as_object).cloned();
            let value = match (entries(file), value) {
                (Some(there), Value::Object(value)) => Value::Object(merged(&there, &entries(before).unwrap_or(none), value)),
                _ => value.clone(),
            };
            keys.insert(key.clone(), value);
        }
    }
    keys.retain(|key, _| after.contains_key(key) || !before.contains_key(key));
    keys
}

/// Writes the keys that went from `before` to `after`, the rest of the file as it is now: what another process wrote
/// meanwhile stays. Why it could not: `file.unparsed` for a file that does not read, or holds over 1 MiB;
/// `file.unwritable` otherwise.
pub fn write(before: &Map<String, Value>, after: &Map<String, Value>) -> Result<(), CommandError> {
    let Some(path) = path() else { return Ok(()) };
    let unparsed = |why: String| CommandError::new("file.unparsed", format!("`{}` {why}: mend it, then set the key again", path.display()));
    let unwritable = |why: String| CommandError::new("file.unwritable", why);
    let text = match std::fs::metadata(&path) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Ok(metadata) if metadata.len() > MAX => return Err(unparsed(format!("holds over {MAX} bytes"))),
        _ => std::fs::read_to_string(&path).map_err(|error| unwritable(format!("`{}` cannot be read: {error}", path.display())))?,
    };
    let written = labcraft_engine::settings::write_keys(&text, before, after).map_err(|why| unparsed(format!("does not read as TOML ({why})")))?;
    if written == text {
        return Ok(());
    }
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder).map_err(|error| unwritable(format!("`{}` cannot be made: {error}", folder.display())))?;
    }
    craft_atomic::atomic_write(&path, written.as_bytes()).map_err(|error| unwritable(format!("`{}` cannot be written: {error}", path.display())))
}

/// The session takes the keys of the user, and writes them each time a command changes them; it does not draw with
/// them (commands.md 9.7). What is wrong with the file, if anything.
pub fn give(session: &mut labcraft_engine::Session) -> Option<String> {
    give_read(session, read())
}

/// As [`give`], the keys and what is wrong with the file as [`read`] gave them.
pub fn give_read(session: &mut labcraft_engine::Session, (keys, problem): (Map<String, Value>, Option<String>)) -> Option<String> {
    session.set_user_settings(&keys);
    session.draw_without_user_settings();
    session.on_user_settings(Box::new(write));
    problem
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn keys(value: Value) -> Map<String, Value> {
        value.as_object().cloned().unwrap_or_default()
    }

    /// commands.md 9.7: the file repaired wins, but for what the window changed since it read or wrote it last.
    #[test]
    fn a_file_read_again_wins_but_for_what_the_window_changed_meanwhile() {
        let file = keys(json!({ "a": 1, "b": 2, "c": 3, "only.in.file": true }));
        // It never read: the window started from its defaults, with nothing.
        assert_eq!(merged(&file, &Map::new(), &Map::new()), file);
        assert_eq!(
            merged(&file, &Map::new(), &keys(json!({ "b": 20, "d": 4 }))),
            keys(json!({ "a": 1, "b": 20, "c": 3, "d": 4, "only.in.file": true }))
        );
        // It read once: `a` is as it was, which the file changed; `b` changed here; `c` was put back to its default here.
        let before = keys(json!({ "a": 0, "b": 0, "c": 0 }));
        assert_eq!(merged(&file, &before, &keys(json!({ "a": 0, "b": 5 }))), keys(json!({ "a": 1, "b": 5, "only.in.file": true })));
        // A table is merged entry by entry: a policy kept here meanwhile leaves those of the file.
        let policies = |of: Value| keys(json!({ "ai.policies": of }));
        let file = policies(json!({ "one": { "/a": "ask" }, "two": { "/a": "all" } }));
        let window = policies(json!({ "one": { "/b": "edits" } }));
        let expected = policies(json!({ "one": { "/a": "ask", "/b": "edits" }, "two": { "/a": "all" } }));
        assert_eq!(merged(&file, &Map::new(), &window), expected);
    }
}
