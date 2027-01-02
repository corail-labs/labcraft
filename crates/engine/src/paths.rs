//! The paths that commands take (`docs/commands.md`, section 2): relative to the root of the project and written with
//! `/`; `..` never leaves the root, an absolute path must be inside it, a link counts by its target; hidden names are out
//! of reach but `.labcraft/`; and the forms that Windows reads as devices, streams, other machines or short names are
//! refused before anything touches the files, then checked again once the path is resolved.
//!
//! These forms are refused on every system, not on Windows alone, so that a project behaves the same wherever it is
//! opened and a test of the rules runs anywhere.

use std::path::{Component, Path, PathBuf, Prefix};

use labcraft_check::kept_by_windows;

use crate::error::CommandError;
use crate::shipped::PREFIX;
use crate::workspace::{Kind, Workspace};

/// A path holds at most this many names, as a walk goes 32 levels deep below the root it is given, which can itself be
/// deep on the disk *(proposed)*.
const MAX_LEVELS: usize = 64;
/// And at most this many bytes *(proposed)*.
const MAX_PATH: usize = 4096;

/// Why a root is refused (`docs/mcp.md`, 1): the user's home folder, a folder above it, or the root of a drive, from
/// which an agent would reach every program under it. The same rule bounds `--allow-path` and the folder that an answer
/// of the window covers (io.md 4).
pub fn too_wide(root: &Path, home: Option<&Path>) -> Option<&'static str> {
    if root.parent().is_none() {
        return Some("is the root of a drive");
    }
    match home {
        Some(home) if home == root => Some("is the home folder"),
        Some(home) if home.starts_with(root) => Some("holds the home folder"),
        _ => None,
    }
}

/// A path of a command, once judged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    /// In the project: where it is, and how reports show it, from the root, with `/`.
    Project { path: PathBuf, shown: String, exists: bool },
    /// A file of a shipped library, `<labcraft>/visa/open.lcf`, read only.
    Shipped(String),
    /// A file of a library of another folder, `<linked>/meas/read_volts.lcf`, read only too: where it is, and how reports show it. Only
    /// `linked::reading::judge` gives one.
    Linked { path: PathBuf, shown: String, exists: bool },
}

/// What a file of a command may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// A `.lcf`, `.lct` or simulation file.
    File,
    /// A simulation file only.
    Simulation,
    /// A folder, or a program file, as `fmt` takes them.
    FileOrFolder,
    /// A library folder.
    Folder,
    /// The trace of a run, which is only read: any file.
    Trace,
    /// The picture of a diagram: a `.png` or a `.svg`.
    Picture,
    /// The manifest `labcraft.toml` of a library, which only the commands of a library write (commands.md 6.7).
    Manifest,
}

fn outside(parameter: &str, message: impl Into<String>) -> CommandError {
    CommandError::of("path.outside_project", parameter, message)
}

fn invalid(parameter: &str, message: impl Into<String>) -> CommandError {
    CommandError::of("path.invalid", parameter, message)
}

/// The forms that Windows reads as something other than a file of the folder: refused as written, before any call.
pub(crate) fn refuse_windows_forms(given: &str, parameter: &str) -> Result<(), CommandError> {
    let slashed = given.replace('\\', "/");
    if slashed.starts_with("//") || slashed.starts_with("/??/") {
        return Err(invalid(parameter, format!("`{given}` names another machine or a device, not a file of the project")));
    }
    let bytes = slashed.as_bytes();
    let drive = bytes.len() >= 2 && bytes.first().is_some_and(u8::is_ascii_alphabetic) && bytes.get(1) == Some(&b':');
    if drive && bytes.get(2) != Some(&b'/') {
        return Err(invalid(parameter, format!("`{given}` is relative to the current folder of a drive: give a path from the root of the project")));
    }
    let names = slashed.split('/').skip(usize::from(drive));
    for name in names {
        if name.contains(':') {
            return Err(invalid(parameter, format!("`{name}` holds `:`, which Windows reads as a stream of a file")));
        }
        let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
        if !stem.is_empty() && kept_by_windows(stem) {
            return Err(invalid(parameter, format!("Windows keeps `{stem}` for a device, whatever its extension (`LC2025`)")));
        }
        if is_short_name(name) {
            return Err(invalid(parameter, format!("`{name}` looks like a short 8.3 name, which may name another file: give its full name")));
        }
    }
    Ok(())
}

/// `PROGRA~1`, `MYFILE~12.LCF`: a `~` followed by digits that end the name before its extension.
fn is_short_name(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name);
    stem.rsplit_once('~').is_some_and(|(before, digits)| !before.is_empty() && !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
}

/// As the walk reads it: `.LCF` is no program, and `check` would never see the file.
fn extension_of(path: &Path) -> Option<String> {
    path.extension().map(|extension| extension.to_string_lossy().into_owned())
}

/// A name that starts with `.` is hidden, but `.labcraft`.
fn hidden(name: &str) -> bool {
    name.starts_with('.') && name != ".labcraft" && name != "." && name != ".."
}

/// Judges a path that must be in the project: where it is, how reports show it, and whether it exists. A shipped file
/// is refused by `judge` itself (`path.outside_project`), so a command that writes, or reads only its own files, takes
/// its paths here.
pub fn in_project(ws: &dyn Workspace, root: &Path, given: &str, parameter: &str, wanted: Wanted) -> Result<(PathBuf, String, bool), CommandError> {
    match judge(ws, root, given, parameter, wanted, false)? {
        Place::Project { path, shown, exists } => Ok((path, shown, exists)),
        // Never reached, as `judge` refuses a shipped file first; said in the same words all the same.
        Place::Shipped(_) | Place::Linked { .. } => Err(outside(parameter, "a shipped library is never written")),
    }
}

/// As `in_project`, for a path that must exist: `path.not_found` otherwise.
pub fn existing_in_project(ws: &dyn Workspace, root: &Path, given: &str, parameter: &str, wanted: Wanted) -> Result<(PathBuf, String), CommandError> {
    match in_project(ws, root, given, parameter, wanted)? {
        (path, shown, true) => Ok((path, shown)),
        (_, shown, false) => Err(CommandError::of("path.not_found", parameter, format!("`{shown}` does not exist"))),
    }
}

/// A path that holds a NUL, or too much: each missing level of it would cost a call to the file system, so it is bounded first, as a walk
/// is (`docs/cli.md`, 1).
fn refuse_unbounded(given: &str, parameter: &str) -> Result<(), CommandError> {
    if given.contains('\0') {
        return Err(invalid(parameter, "a path holds no NUL character"));
    }
    let levels = given.split(['/', '\\']).filter(|name| !name.is_empty() && *name != ".").count();
    if given.len() > MAX_PATH || levels > MAX_LEVELS {
        return Err(invalid(parameter, format!("a path holds at most {MAX_LEVELS} names and {MAX_PATH} bytes")));
    }
    Ok(())
}

/// A folder outside the project, absolute or relative to its root, which the user alone names (commands.md 9.12): where it is, its links
/// followed. The forms of another machine and of a device are refused as written, and again once the links are followed.
pub(crate) fn folder_outside(ws: &dyn Workspace, root: &Path, given: &str, parameter: &str) -> Result<PathBuf, CommandError> {
    if given.is_empty() {
        return Err(invalid(parameter, "the path is empty"));
    }
    refuse_unbounded(given, parameter)?;
    if given.starts_with(PREFIX) || given.starts_with(labcraft_check::LINKED) {
        let message = format!("`{given}` is how reports name a library that the project can use already, and no folder");
        return Err(CommandError::of("params.invalid", parameter, message));
    }
    refuse_windows_forms(given, parameter)?;
    let slashed = given.replace('\\', "/");
    let found = if slashed.starts_with('/') || slashed.as_bytes().get(1) == Some(&b':') {
        ws.canonicalize(Path::new(given))
    } else {
        // A `..` goes up from where the links before it lead, on every system.
        slashed.split('/').filter(|name| !matches!(*name, "" | ".")).try_fold(root.to_path_buf(), |mut folder, name| {
            if name != ".." {
                return ws.canonicalize(&folder.join(name));
            }
            folder.pop();
            Ok(folder)
        })
    };
    let found = found.map_err(|error| match error.kind() {
        std::io::ErrorKind::NotFound => CommandError::of("path.not_found", parameter, format!("there is no folder `{given}`")),
        _ => CommandError::of("file.unreadable", parameter, format!("`{given}` cannot be read: {}", crate::walk::io_text(&error))),
    })?;
    if is_of_another_machine(&found, root) {
        return Err(invalid(parameter, format!("`{given}` leads to another machine or a device")));
    }
    if ws.metadata(&found).map(|metadata| metadata.kind).ok() != Some(Kind::Folder) {
        return Err(invalid(parameter, format!("`{given}` is a file, not the folder of a library")));
    }
    if found.starts_with(root) {
        let message = format!("`{given}` is in the project: a folder of it is a library already, which a `use` finds with no entry");
        return Err(CommandError::of("params.invalid", parameter, message));
    }
    Ok(found)
}

/// What names a file of a library of `dependencies`, `<linked>/meas/raw/twice.lcf`: the library, `meas`, and the path below its folder.
pub(crate) fn linked_parts(given: &str, parameter: &str) -> Result<(String, String), CommandError> {
    refuse_unbounded(given, parameter)?;
    let rest = given.strip_prefix(labcraft_check::LINKED).unwrap_or(given).replace('\\', "/");
    refuse_windows_forms(&rest, parameter)?;
    let split = rest.split_once('/').filter(|_| !rest.split('/').any(|name| matches!(name, "" | "." | "..")));
    let Some((library, below)) = split else {
        return Err(invalid(parameter, format!("`{given}` is not the name of a file of a library of `dependencies`")));
    };
    Ok((labcraft_types::normalize(library).into_owned(), below.to_owned()))
}

/// A file of the library `name` of `dependencies`, whose folder is `place`, without links: read, never written. A hidden name is out
/// of reach, `.labcraft` too, which is that of the project where the library lives, and a link counts by its target, which must be in the folder.
pub(crate) fn in_linked(
    ws: &dyn Workspace,
    place: &Path,
    (name, below): (&str, &str),
    parameter: &str,
    wanted: Wanted,
) -> Result<Place, CommandError> {
    let shown = |below: &str| format!("{}{name}/{below}", labcraft_check::LINKED);
    let refuse_hidden = |below: &str| match below.split('/').find(|name| name.starts_with('.')) {
        Some(name) => Err(outside(parameter, format!("`{name}` is hidden: files and folders whose name starts with `.` are out of reach"))),
        None => Ok(()),
    };
    refuse_hidden(below)?;
    let path: PathBuf = place.join(below.split('/').collect::<PathBuf>());
    let (path, below, exists) = match ws.canonicalize(&path) {
        Ok(real) => {
            let Ok(inside) = real.strip_prefix(place) else {
                return Err(outside(parameter, format!("`{}` leads out of the library through a link", shown(below))));
            };
            let inside = crate::walk::slashed(inside);
            refuse_windows_forms(&inside, parameter)?;
            refuse_hidden(&inside)?;
            (real, inside, true)
        }
        Err(_) => (path, below.to_owned(), false),
    };
    let shown = shown(&below);
    judge_kind(ws, &path, &shown, exists, parameter, wanted)?;
    Ok(Place::Linked { path, shown, exists })
}

/// Whether a path without links is on a network share or a device that is not that of the project.
fn is_of_another_machine(path: &Path, root: &Path) -> bool {
    let (Some(Component::Prefix(found)), first) = (path.components().next(), root.components().next()) else { return false };
    matches!(found.kind(), Prefix::UNC(..) | Prefix::VerbatimUNC(..) | Prefix::DeviceNS(_)) && first != Some(Component::Prefix(found))
}

/// The path from the folder `from` to `to`, with `/`, both without links: `None` when there is none, on another drive, or when a name of it
/// is no text.
pub(crate) fn relative(from: &Path, to: &Path) -> Option<String> {
    let (from, to): (Vec<Component<'_>>, Vec<Component<'_>>) = (from.components().collect(), to.components().collect());
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let (up, down) = (from.get(shared..)?, to.get(shared..)?);
    if !up.iter().chain(down).all(|part| matches!(part, Component::Normal(_))) {
        return None;
    }
    let down: Option<Vec<&str>> = down.iter().map(|part| part.as_os_str().to_str()).collect();
    let parts: Vec<&str> = std::iter::repeat_n("..", up.len()).chain(down?).collect();
    Some(if parts.is_empty() { ".".to_owned() } else { parts.join("/") })
}

/// Judges the path of a parameter against the root of the project, `root` being without links.
pub fn judge(ws: &dyn Workspace, root: &Path, given: &str, parameter: &str, wanted: Wanted, shipped_allowed: bool) -> Result<Place, CommandError> {
    if given.is_empty() {
        return Err(invalid(parameter, "the path is empty"));
    }
    if let Some(rest) = given.strip_prefix(PREFIX) {
        if !shipped_allowed {
            return Err(outside(parameter, "a shipped library is never written"));
        }
        if rest.split('/').any(|name| name.is_empty() || name == "." || name == "..") {
            return Err(invalid(parameter, format!("`{given}` is not the name of a shipped file")));
        }
        judge_name(Path::new(rest), given, parameter, wanted)?;
        return Ok(Place::Shipped(given.to_owned()));
    }
    refuse_unbounded(given, parameter)?;
    refuse_windows_forms(given, parameter)?;
    let slashed = given.replace('\\', "/");
    let absolute = slashed.starts_with('/') || slashed.as_bytes().get(1) == Some(&b':');
    let relative: String = if absolute {
        let real = ws.canonicalize(Path::new(given)).ok();
        let inside = |path: &Path| path.strip_prefix(root).ok().map(|rest| rest.to_string_lossy().replace('\\', "/"));
        // An absolute path that does not exist yet is judged by the deepest folder of it that does.
        let found = real.as_deref().and_then(inside).or_else(|| {
            let mut existing = Path::new(given);
            let mut names: Vec<String> = Vec::new();
            let folder = loop {
                names.push(existing.file_name()?.to_string_lossy().into_owned());
                existing = existing.parent()?;
                if let Ok(folder) = ws.canonicalize(existing) {
                    break folder;
                }
            };
            let rest = inside(&folder)?;
            names.reverse();
            Some(if rest.is_empty() { names.join("/") } else { format!("{rest}/{}", names.join("/")) })
        });
        found.ok_or_else(|| outside(parameter, format!("`{given}` is not inside the project")))?
    } else {
        slashed
    };
    let mut parts: Vec<&str> = Vec::new();
    for name in relative.split('/') {
        match name {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(outside(parameter, format!("`{given}` leaves the root of the project")));
                }
            }
            name if hidden(name) => {
                return Err(outside(parameter, format!("`{name}` is hidden: files and folders whose name starts with `.` are out of reach")));
            }
            name => parts.push(name),
        }
    }
    // How reports name the files of a library of `dependencies` (cli.md 3), which no command of the project writes.
    if parts.first().is_some_and(|first| labcraft_check::LINKED.strip_suffix('/') == Some(*first)) {
        return Err(outside(parameter, "a library of another folder is never written here: edit it where it is"));
    }
    let shown_lexical = parts.join("/");
    let mut path = root.to_path_buf();
    path.extend(&parts);
    // A link counts by its target: the deepest part that exists, resolved, must stay inside the root.
    let mut existing = path.as_path();
    let mut rest: Vec<&std::ffi::OsStr> = Vec::new();
    let resolved = loop {
        match ws.canonicalize(existing) {
            Ok(real) => break Some(real),
            Err(_) => {
                let (Some(parent), Some(name)) = (existing.parent(), existing.file_name()) else { break None };
                rest.push(name);
                existing = parent;
            }
        }
    };
    let Some(mut real) = resolved else { return Err(outside(parameter, format!("`{given}` is not inside the project"))) };
    if !real.starts_with(root) {
        return Err(outside(parameter, format!("`{given}` leads out of the project through a link")));
    }
    let exists = rest.is_empty();
    for name in rest.iter().rev() {
        real.push(name);
    }
    let shown = match real.strip_prefix(root) {
        Ok(inside) if exists => inside.to_string_lossy().replace('\\', "/"),
        _ => shown_lexical,
    };
    // The name as resolved: a link to a device, a stream or a hidden folder is refused as its spelling would be.
    refuse_windows_forms(&shown, parameter)?;
    let shown = if shown.is_empty() { ".".to_owned() } else { shown };
    let resolved: Vec<String> = real
        .strip_prefix(root)
        .map(|inside| inside.components().map(|part| part.as_os_str().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    if let Some(name) = resolved.iter().find(|name| hidden(name)) {
        return Err(outside(parameter, format!("`{given}` leads through a link to `{name}`, which is hidden")));
    }
    judge_kind(ws, &real, &shown, exists, parameter, wanted)?;
    Ok(Place::Project { path: real, shown, exists })
}

fn judge_kind(ws: &dyn Workspace, path: &Path, shown: &str, exists: bool, parameter: &str, wanted: Wanted) -> Result<(), CommandError> {
    let is_folder = exists && ws.metadata(path).is_ok_and(|metadata| metadata.kind == Kind::Folder);
    judge_extension(path, shown, exists, is_folder, parameter, wanted)
}

/// A shipped file, judged by its name alone: it is a file.
fn judge_name(path: &Path, shown: &str, parameter: &str, wanted: Wanted) -> Result<(), CommandError> {
    judge_extension(path, shown, true, false, parameter, wanted)
}

fn judge_extension(path: &Path, shown: &str, exists: bool, is_folder: bool, parameter: &str, wanted: Wanted) -> Result<(), CommandError> {
    let extension = extension_of(path);
    let program = matches!(extension.as_deref(), Some("lcf" | "lct"));
    let simulation = extension.as_deref() == Some("toml");
    let manifest = path.file_name().is_some_and(|name| name.to_string_lossy().eq_ignore_ascii_case("labcraft.toml"));
    if manifest && wanted != Wanted::Manifest {
        return Err(outside(parameter, "`labcraft.toml` is the manifest of a library, which no command writes or reads"));
    }
    match wanted {
        Wanted::Manifest if manifest && !is_folder => Ok(()),
        Wanted::Manifest => Err(invalid(parameter, format!("`{shown}` is not the manifest `labcraft.toml` of a library"))),
        Wanted::Folder if exists && !is_folder => Err(invalid(parameter, format!("`{shown}` is a file, not a library folder"))),
        Wanted::Folder => Ok(()),
        Wanted::FileOrFolder if is_folder || program => Ok(()),
        Wanted::FileOrFolder => Err(invalid(parameter, format!("`{shown}` is neither a folder nor a `.lcf` or `.lct` file"))),
        _ if is_folder => Err(invalid(parameter, format!("`{shown}` is a folder, not a file"))),
        Wanted::Trace => Ok(()),
        Wanted::Picture if matches!(extension.as_deref(), Some("png" | "svg")) => Ok(()),
        Wanted::Picture => Err(invalid(parameter, format!("`{shown}` does not end with `.png` or `.svg`"))),
        Wanted::File if program || simulation => Ok(()),
        Wanted::Simulation if simulation => Ok(()),
        Wanted::Simulation => Err(invalid(parameter, format!("`{shown}` is not a simulation file: the extension is `.toml`"))),
        Wanted::File => Err(invalid(parameter, format!("`{shown}` is not a `.lcf`, `.lct` or simulation (`.toml`) file"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workspace::Memory;

    fn project() -> Memory {
        let memory = Memory::new();
        memory.put("/p/main.lcf", "fn main()\n");
        memory.put("/p/lib/a.lcf", "fn a()\n");
        memory.put("/p/bench.toml", "");
        memory.put("/outside/x.lcf", "fn x()\n");
        memory.put_link("/p/out", "/outside");
        memory.put_link("/p/inner", "/p/lib");
        memory.put("/p/.secret/s.lcf", "fn s()\n");
        memory.put_link("/p/plain", "/p/.secret");
        memory
    }

    fn judged(given: &str, wanted: Wanted) -> Result<Place, CommandError> {
        judge(&project(), Path::new("/p"), given, "path", wanted, true)
    }

    fn code(given: &str) -> &'static str {
        judged(given, Wanted::File).unwrap_err().code
    }

    #[test]
    fn a_path_inside_is_shown_from_the_root() {
        assert_eq!(
            judged("lib/./a.lcf", Wanted::File).unwrap(),
            Place::Project { path: PathBuf::from("/p/lib/a.lcf"), shown: "lib/a.lcf".to_owned(), exists: true }
        );
        assert_eq!(
            judged("lib\\new.lcf", Wanted::File).unwrap(),
            Place::Project { path: PathBuf::from("/p/lib/new.lcf"), shown: "lib/new.lcf".to_owned(), exists: false }
        );
        assert_eq!(
            judged("/p/main.lcf", Wanted::File).unwrap(),
            Place::Project { path: PathBuf::from("/p/main.lcf"), shown: "main.lcf".to_owned(), exists: true }
        );
    }

    #[test]
    fn a_path_that_leaves_the_root_is_outside_by_dots_by_its_spelling_or_through_a_link() {
        assert_eq!(code("../outside/x.lcf"), "path.outside_project");
        assert_eq!(code("lib/../../outside/x.lcf"), "path.outside_project");
        assert_eq!(code("/outside/x.lcf"), "path.outside_project");
        assert_eq!(code("out/x.lcf"), "path.outside_project");
        assert_eq!(code("out/new.lcf"), "path.outside_project", "a new file through a link out");
        assert!(judged("inner/a.lcf", Wanted::File).is_ok(), "a link that stays inside is followed");
    }

    #[test]
    fn hidden_names_are_out_of_reach_but_labcraft() {
        assert_eq!(code(".git/config.toml"), "path.outside_project");
        assert_eq!(code("lib/.env.lcf"), "path.outside_project");
        assert!(judged(".labcraft/runs/a.toml", Wanted::File).is_ok());
        assert_eq!(code("plain/s.lcf"), "path.outside_project", "a hidden folder through a link");
        assert_eq!(code("plain/new.lcf"), "path.outside_project");
    }

    #[test]
    fn a_path_too_deep_or_too_long_is_refused_before_anything_resolves_it() {
        assert_eq!(code(&"a/".repeat(65)), "path.invalid");
        assert_eq!(code(&format!("{}.lcf", "a".repeat(4096))), "path.invalid");
        assert!(judged(&format!("{}x.lcf", "a/".repeat(63)), Wanted::File).is_ok(), "64 names");
    }

    #[test]
    fn an_absolute_path_into_a_folder_to_make_is_inside() {
        assert_eq!(
            judged("/p/new/deeper/a.lcf", Wanted::File).unwrap(),
            Place::Project { path: PathBuf::from("/p/new/deeper/a.lcf"), shown: "new/deeper/a.lcf".to_owned(), exists: false }
        );
    }

    #[test]
    fn the_forms_windows_reads_otherwise_are_invalid_on_every_system() {
        for given in ["\\\\server\\share\\a.lcf", "//server/share/a.lcf", "\\\\?\\UNC\\s\\a.lcf", "\\\\.\\COM1", "\\??\\C:\\a.lcf", "C:a.lcf"] {
            assert_eq!(code(given), "path.invalid", "{given}");
        }
        for given in ["notes.txt:a.lcf", "nul", "NUL.lcf", "lib/com1.lcf", "con.tar.lcf", "PROGRA~1/a.lcf", "MAIN~12.LCF"] {
            assert_eq!(code(given), "path.invalid", "{given}");
        }
        assert!(judged("tilde~a.lcf", Wanted::File).is_ok(), "a tilde alone is a name");
        assert!(judged("console.lcf", Wanted::File).is_ok(), "only the names themselves are kept");
    }

    #[test]
    fn an_extension_the_command_does_not_take_is_invalid_and_the_manifest_is_out_of_reach() {
        assert_eq!(code("notes.txt"), "path.invalid");
        assert_eq!(code("B.LCF"), "path.invalid", "the walk reads `.lcf` only, so `check` would never see it");
        assert_eq!(code("b.Toml"), "path.invalid");
        assert_eq!(code("lib"), "path.invalid", "a folder is not a file");
        assert_eq!(code("labcraft.toml"), "path.outside_project");
        assert_eq!(judged("main.lcf", Wanted::Simulation).unwrap_err().code, "path.invalid");
        assert!(judged("lib", Wanted::Folder).is_ok());
        assert!(judged("lib", Wanted::FileOrFolder).is_ok());
        assert_eq!(judged("main.lcf", Wanted::Folder).unwrap_err().code, "path.invalid");
    }

    #[test]
    fn a_shipped_file_is_read_only() {
        assert_eq!(judged("<labcraft>/visa/open.lcf", Wanted::File).unwrap(), Place::Shipped("<labcraft>/visa/open.lcf".to_owned()));
        let error = judge(&project(), Path::new("/p"), "<labcraft>/visa/open.lcf", "path", Wanted::File, false).unwrap_err();
        assert_eq!(error.code, "path.outside_project");
        assert_eq!(code("<labcraft>/visa/../x.lcf"), "path.invalid");
        assert_eq!(judged("<labcraft>/visa/open.lcf", Wanted::Simulation).unwrap_err().code, "path.invalid");
    }

    #[test]
    fn a_file_of_a_library_of_another_folder_is_out_of_reach() {
        for path in ["<linked>/meas/f.lcf", "./<linked>/meas/f.lcf", "<linked>\\meas\\f.lcf", "sub/../<linked>/meas/f.lcf"] {
            assert_eq!(code(path), "path.outside_project", "{path}");
        }
    }

    #[test]
    fn a_folder_outside_is_reached_and_one_of_the_project_or_of_another_machine_is_not() {
        let memory = project();
        memory.put("/bench/meas/f.lcf", "fn f()\n");
        memory.put_link("/shared", "/bench/meas");
        memory.put_link("/back", "/p/lib");
        memory.put_link("/round", "/round");
        let outside = |given: &str| folder_outside(&memory, Path::new("/p"), given, "from").map_err(|error| error.code);
        for given in ["../bench/meas", "/bench/meas", "/bench/./meas/", "..\\bench\\meas", "lib/../../bench/meas", "/shared", "../shared"] {
            assert_eq!(outside(given), Ok(PathBuf::from("/bench/meas")), "{given}");
        }
        for given in [".", "lib", "../p/lib", "/p", "/back", "inner", "out/../p", "<labcraft>/visa", "<linked>/meas"] {
            assert_eq!(outside(given), Err("params.invalid"), "{given}");
        }
        for given in [
            "",
            "//server/share/meas",
            "\\\\server\\share",
            "\\\\?\\C:\\meas",
            "\\\\.\\COM1",
            "C:meas",
            "../nul",
            "../a:b",
            "../PROGRA~1",
            "../a\0",
            "../bench/meas/f.lcf",
        ] {
            assert_eq!(outside(given), Err("path.invalid"), "{given}");
        }
        assert_eq!(outside(&"../".repeat(65)), Err("path.invalid"));
        assert_eq!(outside("../nowhere"), Err("path.not_found"));
        assert_eq!(outside("/round"), Err("file.unreadable"));
    }

    #[test]
    fn a_path_from_a_folder_to_another_is_written_with_slashes() {
        let from_to = |from: &str, to: &str| relative(Path::new(from), Path::new(to));
        assert_eq!(from_to("/a/bench_b", "/a/bench_a/meas").as_deref(), Some("../bench_a/meas"));
        assert_eq!(from_to("/a/b", "/a").as_deref(), Some(".."));
        assert_eq!(from_to("/a", "/c/d").as_deref(), Some("../c/d"));
        #[cfg(windows)]
        {
            let remote = |path: &str, root: &str| is_of_another_machine(Path::new(path), Path::new(root));
            assert_eq!(from_to(r"\\?\D:\a\b", r"\\?\D:\c").as_deref(), Some("../../c"));
            assert_eq!(from_to(r"\\?\D:\a\b", r"\\?\C:\c"), None, "another drive");
            assert!(remote(r"\\?\UNC\s\x\c", r"\\?\D:\a"));
            assert!(!remote(r"\\?\UNC\s\x\c", r"\\?\UNC\s\x\a"), "the project is there too");
            assert!(!remote(r"\\?\C:\c", r"\\?\D:\a"));
        }
    }

    #[test]
    fn a_path_in_the_project_refuses_a_shipped_file_and_may_have_to_exist() {
        let memory = project();
        let root = Path::new("/p");
        let error = in_project(&memory, root, "<labcraft>/visa", "folder", Wanted::Folder).unwrap_err();
        assert_eq!((error.code, error.message.as_str()), ("path.outside_project", "a shipped library is never written"));
        assert_eq!(in_project(&memory, root, "new", "folder", Wanted::Folder).unwrap(), (PathBuf::from("/p/new"), "new".to_owned(), false));
        assert_eq!(existing_in_project(&memory, root, "lib", "folder", Wanted::Folder).unwrap(), (PathBuf::from("/p/lib"), "lib".to_owned()));
        let error = existing_in_project(&memory, root, "new", "folder", Wanted::Folder).unwrap_err();
        assert_eq!((error.code, error.message.as_str()), ("path.not_found", "`new` does not exist"));
    }
}
