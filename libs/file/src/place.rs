//! Where a path of a call leads (`docs/io.md`, section 5): relative to the project, `/` between folders on every system and
//! `\` too on Windows; its real form, which judges whether it is inside the project; and whether it is under a hidden name.
//! The paths of a call are resolved once, at the call (libs/file, "What `file` guarantees"), and the call acts on the real
//! form it judged. The system resolves that form again when it acts: within a run the keys of the calls keep another call
//! from changing it meanwhile, but another process could still put a link in the place of a folder.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};

use labcraft_runtime::io::{hidden, plain, real_form};

use crate::run::Kind;

/// The project of the run, in the two forms a path is compared with.
#[derive(Clone, Debug)]
pub(crate) struct Project {
    /// Its real form (links, `..` and case resolved), which the real form of a path is compared with; none for a run of a
    /// test, whose relative paths lead from the current folder and of which nothing is inside.
    real: Option<PathBuf>,
    /// The same, in the form a path given is joined to: on Windows without `\\?\`, under which `/` and `..` would be
    /// names.
    base: Option<PathBuf>,
}

impl Project {
    pub(crate) fn of(project: Option<&Path>) -> Project {
        let real = project.map(|project| real_form(project).unwrap_or_else(|| project.to_path_buf()));
        let base = real.as_deref().map(plain);
        Project { real, base }
    }
}

/// A path of a call, resolved.
#[derive(Clone, Debug)]
pub(crate) struct Target {
    /// As the program gave it, for the messages.
    pub given: String,
    /// What the call acts on: the real form, else the path as given, joined to the project, which the system resolves.
    pub path: PathBuf,
    /// The real form of the path, and, for `delete` and `rename`, which act on a link rather than on what it leads to, of
    /// its entry (the real form of its folder, then its name): each is judged. Empty when it has none.
    pub judged: Vec<PathBuf>,
    /// It has no real form: a `..` climbs from a part that does not exist, or a part exists that does not resolve (a link
    /// that leads nowhere).
    pub formless: bool,
    /// Its last part is a link that leads nowhere, and nothing else is wrong with it: `exists`, `delete` and `rename` judge
    /// and act on the link itself; the other calls, which would follow it, are refused it.
    pub dangling: bool,
    /// Under a hidden name below the project, in its form as given (`..` taken from the text) or in its real form.
    pub hidden: bool,
}

impl Target {
    /// Whether every form judged is under the project, and none under a hidden name: what a run of an agent reaches with no
    /// consent (io.md 5). For `delete` and `rename` (`entries`), the project folder itself is not inside: moving or removing
    /// it needs the consent of io.md 4 (decision of the owner, 2026-11-29).
    pub(crate) fn inside(&self, project: &Project, entries: bool) -> bool {
        let Some(root) = project.real.as_deref() else { return false };
        !self.formless
            && !self.hidden
            && !self.judged.is_empty()
            && self.judged.iter().all(|path| path.starts_with(root) && !(entries && path == root))
    }
}

/// Resolves `given` against the project for a call of `kind`; `agent` for a run of an agent, whose `..` must climb from a
/// part that exists. `delete` and `rename` act on the entry of the path, a link itself rather than what it leads to, and
/// `exists`, `delete` and `rename` take a path whose last part is a link that leads nowhere by that link.
pub(crate) fn resolve(project: &Project, given: &str, kind: Kind, agent: bool) -> Target {
    let entry = kind.on_entries();
    let joined = match &project.base {
        Some(base) => base.join(given),
        None => PathBuf::from(given),
    };
    // Before Windows takes `..` from the text, as it does below (decision of the owner, 2026-11-29).
    let climbs = agent && climbs_from_nothing(&joined);
    // On Windows this is the system's own reading of the text (`GetFullPathNameW`): `/`, `.`, `..`, and the dots and spaces
    // that end a name; elsewhere it only makes a relative path absolute.
    let absolute = std::path::absolute(&joined).unwrap_or(joined);
    let full = real_form(&absolute);
    let entry_form = if entry || full.is_none() { entry_of(&absolute) } else { None };
    // Only the last part does not resolve, and it is a link: one that leads nowhere (decision of 2026-11-29, put to the owner).
    let dangling = full.is_none()
        && entry_form.as_deref().is_some_and(|link| {
            std::fs::symlink_metadata(link).is_ok_and(|metadata| metadata.file_type().is_symlink()) && std::fs::metadata(link).is_err()
        });
    let by_link = dangling && matches!(kind, Kind::Exists | Kind::Delete | Kind::Rename);
    let (full, entry_form) = match (by_link, entry) {
        (true, _) => (entry_form.clone(), entry_form),
        (false, true) => (full, entry_form),
        (false, false) => (full, None),
    };
    let path = if entry { entry_form.clone() } else { full.clone() }.unwrap_or_else(|| absolute.clone());
    let mut judged: Vec<PathBuf> = Vec::new();
    for form in [entry_form.as_ref(), full.as_ref()].into_iter().flatten() {
        if !judged.contains(form) {
            judged.push(form.clone());
        }
    }
    let formless = climbs || full.is_none() || (entry && entry_form.is_none());
    let below = |path: &Path, root: Option<&Path>| root.and_then(|root| path.strip_prefix(root).ok()).is_some_and(hidden);
    let hidden = hidden_as_given(&absolute, project.base.as_deref()) || judged.iter().any(|form| below(form, project.real.as_deref()));
    Target { given: given.to_owned(), path, judged, formless, dangling: dangling && !by_link, hidden }
}

/// The entry `path` names: the real form of its folder, then its last name as given; none when it ends in no name.
fn entry_of(path: &Path) -> Option<PathBuf> {
    let Some(Component::Normal(name)) = path.components().next_back() else { return None };
    let folder = path.parent()?;
    Some(real_form(folder)?.join(name))
}

/// The root of `path` and its names, with its `.` and `..` taken from the text.
fn lexical(path: &Path) -> (Vec<Component<'_>>, Vec<&OsStr>) {
    let (mut root, mut names) = (Vec::new(), Vec::new());
    for part in path.components() {
        match part {
            Component::Prefix(_) | Component::RootDir => root.push(part),
            Component::CurDir => {}
            Component::ParentDir => {
                names.pop();
            }
            Component::Normal(name) => names.push(name),
        }
    }
    (root, names)
}

/// Whether `path`, its `..` taken from the text, has a hidden name below `base`.
fn hidden_as_given(path: &Path, base: Option<&Path>) -> bool {
    let Some(base) = base else { return false };
    let ((root, names), (base_root, base_names)) = (lexical(path), lexical(base));
    root == base_root && names.starts_with(&base_names) && names.iter().skip(base_names.len()).any(|name| name.to_string_lossy().starts_with('.'))
}

/// The path of a start (a root, or the `..` that begin a relative path) and names, in one string: a `PathBuf` pushed name by
/// name costs on Windows the length of what it holds at each push.
fn path_of(start: &OsStr, names: &[&OsStr]) -> PathBuf {
    let mut text = start.to_os_string();
    for (at, name) in names.iter().enumerate() {
        if at > 0 {
            text.push(std::path::MAIN_SEPARATOR_STR);
        }
        text.push(name);
    }
    PathBuf::from(text)
}

/// Whether a `..` of `path` climbs from a part that does not exist, `..` read from the text as Windows reads it: such a
/// path is refused to an agent, on every system (decision of the owner, 2026-11-29). What is known to exist is kept, so
/// that a part is asked of the system at most once while it stays on the way.
fn climbs_from_nothing(path: &Path) -> bool {
    let (mut start, mut rooted, mut names) = (std::ffi::OsString::new(), false, Vec::<&OsStr>::new());
    // The longest way known to exist, and how many names of the way now it shares.
    let (mut known, mut shared): (Vec<&OsStr>, usize) = (Vec::new(), 0);
    for part in path.components() {
        match part {
            Component::Prefix(_) => start.push(part.as_os_str()),
            Component::RootDir => {
                start.push(part.as_os_str());
                rooted = true;
            }
            Component::CurDir => {}
            Component::Normal(name) => {
                if shared == names.len() && known.get(shared) == Some(&name) {
                    shared += 1;
                }
                names.push(name);
            }
            // Above the root is the root; above the start of a relative path, its folder, which exists.
            Component::ParentDir if names.is_empty() => {
                if !rooted {
                    start.push("..");
                    start.push(std::path::MAIN_SEPARATOR_STR);
                }
            }
            Component::ParentDir => {
                if shared < names.len() {
                    if std::fs::symlink_metadata(path_of(&start, &names)).is_err() {
                        return true;
                    }
                    (known, shared) = (names.clone(), names.len());
                }
                names.pop();
                shared = shared.min(names.len());
            }
        }
    }
    false
}

/// The names that Windows keeps for a device, whatever their case and their extension.
const DEVICES: &[&str] = &[
    "con", "prn", "aux", "nul", "conin$", "conout$", "com0", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "com¹", "com²",
    "com³", "lpt0", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9", "lpt¹",
];

/// Why Windows would read `given` as something other than a file or a folder of its folders, which no real form judges:
/// a device (`COM1`, `nul.txt`), a stream of a file (`a.txt:s`), a path of the system (`\\?\`, `\\.\`, `\??\`), a path of
/// another machine (`\\server\share`, `//server/share`, in any form), or one relative to the current folder of a drive (`C:`,
/// `C:a.txt`). Read on every system, so that it is tested anywhere; refused to an agent on Windows only, before any call to
/// the system touches it (decisions of the owner, 2026-11-29): a run could otherwise write to a serial port, or have the
/// system reach another machine, with no consent.
pub(crate) fn windows_form(given: &str) -> Option<String> {
    let slashed = given.replace('\\', "/");
    if slashed.starts_with("//?/") || slashed.starts_with("//./") || slashed.starts_with("/??/") {
        return Some(format!("`{given}` is a path of the system, which names a device or skips its rules"));
    }
    if slashed.starts_with("//") {
        return Some(format!("`{given}` names another machine"));
    }
    let bytes = slashed.as_bytes();
    let drive = bytes.len() >= 2 && bytes.first().is_some_and(u8::is_ascii_alphabetic) && bytes.get(1) == Some(&b':');
    if drive && bytes.get(2) != Some(&b'/') {
        return Some(format!("`{given}` is relative to the current folder of a drive"));
    }
    for name in slashed.split('/').skip(usize::from(drive)) {
        if name.contains(':') {
            return Some(format!("`{name}` holds `:`, which Windows reads as a stream of a file"));
        }
        let stem = name.split('.').next().unwrap_or(name).trim_end_matches([' ', '.']).to_lowercase();
        if DEVICES.contains(&stem.as_str()) {
            return Some(format!("Windows reads `{name}` as a device"));
        }
    }
    None
}
