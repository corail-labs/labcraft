//! `library.move` (commands.md 6.7 and 9.12): functions and types go to another library of the project, and every name of them follows, in
//! one step. What each file names comes from `check` (`Checked::written`). The project is checked as it would be before anything is
//! written: each file must name the same things after as before, and get no diagnostic that it did not have.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::Arc;

use labcraft_check::{Checked, CheckedFile, DeclaredLibrary, Written, case_key, stem};
use labcraft_edit::Prefixes;
use labcraft_types::{Code, Interner, Name, normalize};
use serde_json::{Map, Value, json};

use super::compared::Compared;
use super::library::{checked_of, new_library, refuse_taken};
use super::{Texts, command_error, folders, judge_revisions_of, private, programs_besides, result, shared_bytes, texts};
use crate::error::{CommandError, Needs};
use crate::history::{Author, Change, FolderChange, Renamed};
use crate::params::Params;
use crate::paths::{self, Wanted};
use crate::registry::Command;
use crate::session::Session;

/// The most files that one command moves *(proposed)*.
const MAX_MOVED: usize = 256;

/// A folder of the project: where it is, how commands show it (`.` for the root), and how `check` names its library.
struct Place {
    path: PathBuf,
    shown: String,
    called: String,
}

impl Place {
    fn of(session: &Session, path: PathBuf) -> Place {
        let shown = path.strip_prefix(&session.root).map(crate::walk::slashed).unwrap_or_default();
        Place { path, called: normalize(&shown).replace('/', "."), shown: if shown.is_empty() { ".".to_owned() } else { shown } }
    }

    /// Its file of this name, as commands show it.
    fn file(&self, name: &str) -> String {
        if self.shown == "." { name.to_owned() } else { format!("{}/{name}", self.shown) }
    }
}

/// `library.move`.
pub(crate) fn move_files(session: &mut Session, author: &Author, command: &Command, params: &Params) -> Result<Value, CommandError> {
    judge_revisions_of(session, params, true)?;
    let given = files_of(session, params)?;
    let Some(from) = given.keys().next().and_then(|path| path.parent()).map(|folder| Place::of(session, folder.to_path_buf())) else {
        return Err(CommandError::of("params.invalid", "files", "name at least one function or type to move"));
    };
    if given.keys().any(|path| path.parent() != Some(&from.path)) {
        return Err(CommandError::of("params.invalid", "files", "the files are of several libraries: move those of one library at a time"));
    }
    let folder = params.text("folder")?;
    // With `create`, the library is made in the same step, as `library.create` would.
    let made = if params.bool("create") { Some(new_library(session, folder, "folder", None)?) } else { None };
    let to = match &made {
        Some(made) => made.path.clone(),
        None => paths::existing_in_project(&*session.ws, &session.root, folder, "folder", Wanted::Folder)?.0,
    };
    let to = Place::of(session, to);
    for folder in to.shown.split('/').filter(|_| to.shown != ".") {
        labcraft_edit::library_name(&normalize(folder), "folder").map_err(command_error)?;
    }
    let before = session.root_check_document()?;
    if from.path == to.path {
        let files = given.into_values().collect();
        return result(session, None, &[], false, &before, said(&to, None, files, Vec::new()));
    }
    let is_library = checked_of(session)?.is_some_and(|(checked, _)| checked.libraries.iter().any(|found| found.checked && found.name == to.called));
    if !is_library && to.shown != "." && made.is_none() {
        // The folder becomes a library: its name must be free, as for `library.create`.
        refuse_taken(session, to.called.split('.').next().unwrap_or_default(), "folder")?;
    }
    let session_now = &*session;
    let Some((checked, names)) = checked_of(session_now)? else { return Err(CommandError::internal("the root was not checked")) };
    let project = Project::of(checked, names, &from, &to)?;
    let taken = if made.is_some() { HashMap::new() } else { names_there(session_now, &project, &to)? };
    let moved = project.moved(&given)?;
    if let Some(why) = moved.iter().find_map(|file| project.kept_there(*file, (&from, &to), &taken)) {
        return Err(why);
    }
    let programs = programs_besides(session_now, &Texts::default(), &["lcf", "lct"], &|_, text| project.writes_one_of(text, &moved))?;
    for program in &programs {
        let reads = project.by_shown.contains_key(program.shown.as_str()) || checked.block_files.contains(&program.shown);
        if !reads && project.writes_one_of(&program.text, &moved) {
            let message = format!("`{}` does not parse, and writes the name of what is moved: mend it first", program.shown);
            return Err(CommandError::of("file.unparsed", "files", message));
        }
    }
    project.refuse_what_stays(&moved, &|file| project.kept_there(file, (&from, &to), &taken).is_some())?;

    let moved_names: Vec<String> = moved.iter().filter_map(|file| project.name_of(*file)).map(str::to_owned).collect();
    let made_public: Vec<String> =
        moved_names.iter().filter(|name| project.is_private(project.left, name) || project.is_private(project.to, name)).cloned().collect();
    let new_library = made.is_some().then_some(to.called.as_str());
    let (mut changes, folders_made) = match made {
        Some(made) => (vec![made.manifest], Some(FolderChange::Made(made.folders))),
        None => (Vec::new(), None),
    };
    // A copy of a declaration that stays keeps its name private.
    let gone: Vec<String> = moved_names.iter().filter(|name| !project.stays(&moved, name)).cloned().collect();
    changes.extend(private::without(session_now, &from.shown, &gone)?);
    changes.extend(private::without(session_now, &to.shown, &moved_names)?);
    let manifest = labcraft_check::manifest::shown(&from.shown);
    let has_manifest = match changes.iter().find(|change| change.shown == manifest) {
        Some(change) => change.after.is_some(),
        None => session_now.ws.metadata(&from.path.join(crate::walk::MANIFEST)).is_ok(),
    };
    // The library that they leave is one no more, once nothing is in it.
    let holds_more = programs.iter().any(|program| program.path.parent() == Some(&from.path) && !given.contains_key(&program.path));
    let vanishes = !has_manifest && !holds_more;

    let mut expected: HashMap<String, Expected> = HashMap::new();
    let mut renamed = Vec::new();
    for program in programs {
        let Some(file) = project.by_shown.get(program.shown.as_str()).copied() else { continue };
        let is_moved = moved.contains(&file);
        let shown_after = if is_moved { to.file(program.shown.rsplit('/').next().unwrap_or_default()) } else { program.shown.clone() };
        let (prefixes, uses) = project.after(file, &moved, vanishes);
        expected.insert(shown_after.clone(), Expected { names: project.meant(file, &moved), uses });
        let text = if prefixes.paths.is_empty() && prefixes.uses.is_empty() && prefixes.added.is_empty() {
            None
        } else {
            let limits = &session_now.config.limits;
            Some(labcraft_edit::write_prefixes(&program.shown, &program.text, &prefixes, limits).map_err(command_error)?)
        };
        if !is_moved && text.is_none() {
            continue;
        }
        let old = shared_bytes(session_now, &program.path, program.bytes);
        let new: Arc<[u8]> = text.map_or_else(|| old.clone(), |text| Arc::from(text.into_bytes()));
        if is_moved {
            let path = to.path.join(program.path.file_name().unwrap_or_default());
            // The window names a function by its file.
            let name = stem(&program.shown).into_owned();
            renamed.push(Renamed { from_file: program.shown.clone(), from_name: name.clone(), to_file: shown_after.clone(), to_name: name });
            changes.push(Change { path: program.path, shown: program.shown, before: Some(old), after: None });
            changes.push(Change { path, shown: shown_after, before: None, after: Some(new) });
        } else if new != old {
            changes.push(Change { path: program.path, shown: program.shown, before: Some(old), after: Some(new) });
        }
    }
    judge_after(session_now, &changes, &expected, &renamed, new_library)?;

    let library = project.names_itself(&to);
    let files: Vec<String> = renamed.iter().map(|moved| moved.to_file.clone()).collect();
    let step = folders::write_step(session, author, command.label, folders_made, changes.clone())?;
    for moved in &renamed {
        session.view.declaration_renamed(&moved.from_file, &moved.to_name, &moved.to_file);
    }
    if let Some(number) = step {
        session.history.mark_renamed(number, renamed);
    }
    result(session, step, &changes, false, &before, said(&to, library, files, made_public))
}

/// What the result says beside its files.
fn said(to: &Place, library: Option<String>, files: Vec<String>, made_public: Vec<String>) -> Map<String, Value> {
    let mut extra = Map::new();
    extra.insert("names".to_owned(), json!({ "library": library, "folder": to.shown, "files": files }));
    extra.insert("renamed".to_owned(), json!([]));
    extra.insert("made_public".to_owned(), json!(made_public));
    extra
}

/// The files given, each once, and how commands show them, as the disk writes them.
fn files_of(session: &Session, params: &Params) -> Result<BTreeMap<PathBuf, String>, CommandError> {
    let given = texts(params, "files")?.unwrap_or_default();
    if given.len() > MAX_MOVED {
        return Err(CommandError::of("params.invalid", "files", format!("{} files: at most {MAX_MOVED} are moved at a time", given.len())));
    }
    let mut found = BTreeMap::new();
    for file in &given {
        let (path, shown) = paths::existing_in_project(&*session.ws, &session.root, file, "files", Wanted::File)?;
        if !crate::walk::has_program_extension(&path) {
            return Err(CommandError::of("path.invalid", "files", format!("`{shown}` is no `.lcf` nor `.lct`: only functions and types are moved")));
        }
        let shown = path.strip_prefix(&session.root).map(crate::walk::slashed).unwrap_or(shown);
        found.insert(path, shown);
    }
    Ok(found)
}

/// The names of the library where they go, by [`case_key`], each with its file: those that it declares, and those that its files bear.
fn names_there(session: &Session, project: &Project<'_>, to: &Place) -> Result<HashMap<String, String>, CommandError> {
    let mut taken: HashMap<String, String> = HashMap::new();
    let listed = session.ws.read_dir(&to.path, &mut |entry| {
        // `F.LCF` is no program, and is the file `f.lcf` where names are compared without their case.
        if let Ok(entry) = entry
            && let name = entry.name.to_string_lossy()
            && let Some((_, extension)) = name.rsplit_once('.')
            && matches!(&*case_key(extension), "lcf" | "lct")
        {
            taken.insert(case_key(&stem(&name)), to.file(&name));
        }
    });
    listed
        .map_err(|error| CommandError::of("file.unreadable", "folder", format!("`{}` cannot be read: {}", to.shown, crate::walk::io_text(&error))))?;
    for (index, file) in project.files.iter().enumerate().filter(|(_, file)| file.library == project.to) {
        if let Some(name) = project.name_of(index) {
            taken.entry(case_key(name)).or_insert_with(|| file.shown.to_owned());
        }
    }
    Ok(taken)
}

/// What one file of the project names.
struct FileNames<'c> {
    shown: &'c str,
    library: u32,
    /// Each `use` line, with the library that it finds: `None` for a primitive, or one that is not there.
    uses: Vec<(String, Option<u32>)>,
    written: Vec<Written>,
    /// Each name of `written` once.
    named: Vec<Written>,
    /// The libraries that `written` goes through, as the file writes them.
    through: HashSet<String>,
}

/// The names of the project before the move, and where it goes.
struct Project<'c> {
    checked: &'c Checked,
    names: &'c Interner,
    files: Vec<FileNames<'c>>,
    by_shown: HashMap<&'c str, usize>,
    /// The file of each function and of each type.
    declares: HashMap<(u32, Name), usize>,
    /// The files that write a name of what each file declares.
    users: Vec<Vec<usize>>,
    /// The library that they leave.
    left: u32,
    /// The library where they go: the index after the last when no file made one of its folder yet.
    to: u32,
    to_called: &'c str,
}

/// The files moved with those that must come too, so that each can name what it uses.
struct Closed {
    moved: BTreeSet<usize>,
    /// The first name that needed one of them.
    why: Option<String>,
    /// A file that cannot come stands in the way.
    hopeless: bool,
}

/// How a cycle is taken away: by moving too what the other library uses of the one that they leave, or what uses it there.
#[derive(Clone, Copy)]
enum Along {
    Used,
    Users,
}

/// A library, told apart from the others before and after the move: whether it is of the project, and its name by its folders.
type LibraryKey = (bool, String);

/// What a file must name after the move, and what each of its `use` lines must find.
struct Expected {
    names: Vec<(LibraryKey, String)>,
    uses: Vec<(String, LibraryKey)>,
}

impl<'c> Project<'c> {
    fn of(checked: &'c Checked, names: &'c Interner, from: &Place, to: &'c Place) -> Result<Project<'c>, CommandError> {
        let mut there = checked.libraries.iter().enumerate().filter(|(_, library)| library.checked && library.name == to.called);
        let index = there.next().map_or(checked.libraries.len(), |(index, _)| index);
        if there.next().is_some() {
            let message = format!("two folders of the project have the name `{}`, and cannot be told apart in the files", to.called);
            return Err(CommandError::of("params.invalid", "folder", message));
        }
        let (mut files, mut left) = (Vec::with_capacity(checked.files.len()), u32::MAX);
        let (mut by_shown, mut declares) = (HashMap::new(), HashMap::<(u32, Name), usize>::new());
        for (index, (file, written)) in checked.files.iter().zip(checked.written(names)).enumerate() {
            files.push(FileNames::of(checked, names, file, written));
            by_shown.insert(file.shown.as_str(), index);
            if file.shown.rsplit_once('/').map_or(".", |(folder, _)| folder) == from.shown {
                left = file.library;
            }
            // Of two declarations of a name (`LC2013`, `LC2023`), a name means the one that its file bears, else the first.
            let name = file.file.decl.name();
            let held = declares.entry((file.library, name)).or_insert(index);
            if stem(&file.shown) == names.resolve(name) {
                *held = index;
            }
        }
        let mut users = vec![Vec::new(); files.len()];
        for (index, file) in files.iter().enumerate() {
            let used: BTreeSet<usize> = file.named.iter().filter_map(|name| declares.get(&(name.library, name.name)).copied()).collect();
            for target in used {
                if let Some(users) = users.get_mut(target) {
                    users.push(index);
                }
            }
        }
        let to_index = u32::try_from(index).unwrap_or(u32::MAX);
        Ok(Project { checked, names, files, by_shown, declares, users, left, to: to_index, to_called: &to.called })
    }

    /// The files given, by their indexes.
    fn moved(&self, given: &BTreeMap<PathBuf, String>) -> Result<BTreeSet<usize>, CommandError> {
        let mut moved = BTreeSet::new();
        for shown in given.values() {
            let Some(index) = self.by_shown.get(shown.as_str()).copied() else {
                if self.checked.block_files.contains(shown) {
                    return Err(CommandError::of("params.invalid", "files", format!("`{shown}` is the block of a primitive, and no program")));
                }
                return Err(CommandError::of("file.unparsed", "files", format!("`{shown}` does not parse, so what it names cannot follow")));
            };
            moved.insert(index);
        }
        Ok(moved)
    }

    /// Why a file of the library that they leave cannot go, whatever goes with it: a function or a type of its name is there, case aside
    /// (`path.exists`), or its manifest says of it, by its name, what would be lost without a word.
    fn kept_there(&self, file: usize, (from, to): (&Place, &Place), taken: &HashMap<String, String>) -> Option<CommandError> {
        let (found, name) = (self.files.get(file)?, self.name_of(file)?);
        if let Some(there) = [&*stem(found.shown), name].into_iter().find_map(|name| taken.get(&case_key(name))) {
            return Some(CommandError::of("path.exists", "files", format!("`{}` cannot go there: `{there}` has its name already", found.shown)));
        }
        // A list of the library where it goes would say it of what arrives.
        [(self.left, &from.shown), (self.to, &to.shown)].into_iter().find_map(|(library, folder)| {
            let library = self.checked.libraries.get(library as usize)?;
            let lists = [("always", &library.always), ("atomic", &library.atomic), ("resources", &library.resources)];
            let (key, _) = lists.into_iter().find(|(_, list)| list.iter().any(|listed| self.names.resolve(*listed) == name))?;
            let manifest = labcraft_check::manifest::shown(folder);
            let message = format!("`{manifest}` names `{name}` in its list `{key}`, which does not follow a move: take it out of the list first");
            Some(CommandError::of("params.invalid", "files", message))
        })
    }

    fn name_of(&self, file: usize) -> Option<&'c str> {
        self.checked.files.get(file).map(|file| self.names.resolve(file.file.decl.name()))
    }

    /// Whether a file that stays in the library that they leave declares this name too.
    fn stays(&self, moved: &BTreeSet<usize>, name: &str) -> bool {
        self.files.iter().enumerate().any(|(index, file)| file.library == self.left && !moved.contains(&index) && self.name_of(index) == Some(name))
    }

    fn writes_one_of(&self, text: &str, moved: &BTreeSet<usize>) -> bool {
        moved.iter().filter_map(|file| self.name_of(*file)).any(|name| labcraft_edit::writes_name(text, name))
    }

    /// A library of the project, rather than one that it uses.
    fn is_ours(&self, library: u32) -> bool {
        library == self.to || self.checked.libraries.get(library as usize).is_some_and(|found| found.checked)
    }

    fn folder(&self, library: u32) -> &'c str {
        match self.checked.libraries.get(library as usize) {
            Some(found) => &found.name,
            None => self.to_called,
        }
    }

    /// The library as a message names it.
    fn shown(&self, library: u32) -> String {
        match self.folder(library) {
            "" => self.given_name("").map_or_else(|| "the root of the project".to_owned(), |name| format!("`{name}`")),
            folder => format!("`{folder}`"),
        }
    }

    fn is_private(&self, library: u32, name: &str) -> bool {
        let found = self.checked.libraries.get(library as usize);
        found.zip(self.names.find(name)).is_some_and(|(library, name)| library.private.contains(&name))
    }

    /// The name that the manifest of a folder gives to it.
    fn given_name(&self, folder: &str) -> Option<&'c str> {
        self.checked.libraries.iter().find(|found| found.checked && found.name == folder)?.given_name.as_deref()
    }

    /// The name of the library where they go, as its own files know it.
    fn names_itself(&self, to: &Place) -> Option<String> {
        let of_folder = || to.called.rsplit('.').next().filter(|name| !name.is_empty());
        self.given_name(&to.called).or_else(of_folder).map(str::to_owned)
    }

    /// The file of what a name means; `None` for one that a file that does not read may declare.
    fn target(&self, written: &Written) -> Option<usize> {
        self.declares.get(&(written.library, written.name)).copied()
    }

    /// The library that holds a file after the move.
    fn home(&self, file: usize, moved: &BTreeSet<usize>) -> u32 {
        if moved.contains(&file) { self.to } else { self.files.get(file).map_or(u32::MAX, |file| file.library) }
    }

    /// The library that holds what a name means after the move.
    fn home_of(&self, written: &Written, moved: &BTreeSet<usize>) -> u32 {
        match self.target(written) {
            Some(file) if moved.contains(&file) => self.to,
            _ => written.library,
        }
    }

    fn callable(&self, from: u32, to: u32) -> Vec<String> {
        self.checked.names_between(self.folder(from), self.folder(to))
    }

    /// What a file, of the library `from` after the move, names the library `to`: as it does already when it stays, as its library does,
    /// else the best.
    fn called(&self, file: usize, from: u32, to: u32) -> Option<String> {
        let names = self.callable(from, to);
        let found = self.files.get(file).filter(|file| file.library == from);
        let library = self.checked.libraries.get(from as usize);
        let of_file = |name: &&String| found.is_some_and(|file| file.uses.iter().any(|(used, _)| used == *name));
        let of_library = |name: &&String| library.is_some_and(|found| found.imports.get(*name) == Some(&to));
        names.iter().find(of_file).or_else(|| names.iter().find(of_library)).or_else(|| names.first()).cloned()
    }

    /// The files moved with those without which a name could not be written: what stays in a root without a name or is private there, and
    /// what uses a file that goes to such a root. Each file that comes is looked at once.
    fn close(&self, moved: &BTreeSet<usize>) -> Closed {
        let mut closed = Closed { moved: moved.clone(), why: None, hopeless: false };
        let mut reached: HashMap<(u32, u32), bool> = HashMap::new();
        let mut can_reach = |from: u32, to: u32| *reached.entry((from, to)).or_insert_with(|| !self.callable(from, to).is_empty());
        let mut pending: VecDeque<usize> = moved.iter().copied().collect();
        while let Some(file) = pending.pop_front() {
            let Some(found) = self.files.get(file) else { continue };
            // What it uses, which would stay.
            for written in found.named.iter().filter(|written| written.declared && written.library == self.left && self.left != self.to) {
                let target = self.target(written);
                if target.is_some_and(|target| closed.moved.contains(&target)) {
                    continue;
                }
                let name = self.names.resolve(written.name);
                let hidden = self.is_private(self.left, name);
                if !hidden && can_reach(self.to, self.left) {
                    continue;
                }
                let place = self.shown(self.left);
                let root = self.folder(self.left).is_empty();
                closed.why.get_or_insert_with(|| match (target, hidden) {
                    (None, _) => format!("`{}` uses `{name}`, whose file does not parse", found.shown),
                    (_, true) => format!("`{}` uses `{name}`, which stays, and is private to {place}", found.shown),
                    _ if root => format!("`{}` uses `{name}`, which stays in the root of the project: no library can use the root", found.shown),
                    _ => format!("`{}` uses `{name}`, which stays in {place}, that nothing can use", found.shown),
                });
                match target {
                    Some(target) if closed.moved.insert(target) => pending.push_back(target),
                    Some(_) => {}
                    None => closed.hopeless = true,
                }
            }
            // What uses it, and could no longer.
            for user in self.users.get(file).into_iter().flatten().copied() {
                let Some(using) = self.files.get(user) else { continue };
                if closed.moved.contains(&user) || using.library == self.to || can_reach(using.library, self.to) {
                    continue;
                }
                let name = self.name_of(file).unwrap_or_default();
                closed.why.get_or_insert_with(|| {
                    if self.folder(self.to).is_empty() {
                        format!("`{}` uses `{name}`, which would go to the root of the project: no library can use the root", using.shown)
                    } else {
                        format!("`{}` uses `{name}`, which would go to {}, that nothing can use", using.shown, self.shown(self.to))
                    }
                });
                if using.library != self.left {
                    closed.hopeless = true;
                } else if closed.moved.insert(user) {
                    pending.push_back(user);
                }
            }
        }
        closed
    }

    /// The libraries that each library uses after the move, or before it when nothing moves, each with a file that does.
    fn edges(&self, moved: &BTreeSet<usize>) -> BTreeMap<u32, BTreeMap<u32, usize>> {
        let mut edges: BTreeMap<u32, BTreeMap<u32, usize>> = BTreeMap::new();
        for (index, file) in self.files.iter().enumerate() {
            let from = self.home(index, moved);
            let mut to: BTreeSet<u32> = BTreeSet::new();
            let touched = moved.contains(&index) || file.named.iter().any(|written| self.home_of(written, moved) != written.library);
            for (name, target) in &file.uses {
                // One that names go through stays only for the names that keep it.
                if let Some(target) = target
                    && !(touched && file.through.contains(name))
                {
                    to.insert(*target);
                }
            }
            if touched {
                to.extend(file.named.iter().map(|written| self.home_of(written, moved)));
            }
            let of_library = edges.entry(from).or_default();
            for to in to.into_iter().filter(|to| *to != from && self.is_ours(*to)) {
                of_library.entry(to).or_insert(index);
            }
        }
        edges
    }

    /// Two libraries that would use each other and did not, directly or through others, with what makes it.
    fn cycle(&self, before: &BTreeMap<u32, BTreeMap<u32, usize>>, moved: &BTreeSet<usize>) -> Option<String> {
        let after = self.edges(moved);
        for (from, targets) in &after {
            for (to, by) in targets {
                if before.get(from).is_some_and(|held| held.contains_key(to)) {
                    continue;
                }
                // The way back, with the file that takes its first step.
                let mut seen = HashSet::from([*to]);
                let mut pending = VecDeque::from([(*to, None)]);
                while let Some((library, first)) = pending.pop_front() {
                    for (next, file) in after.get(&library).into_iter().flatten() {
                        let first = first.unwrap_or(*file);
                        if next == from {
                            let shown = |file: usize| self.files.get(file).map_or("", |file| file.shown);
                            let (a, b) = (self.shown(*from), self.shown(*to));
                            return Some(format!("{a} and {b} would use each other, by `{}` and `{}`", shown(*by), shown(first)));
                        }
                        if seen.insert(*next) {
                            pending.push_back((*next, Some(first)));
                        }
                    }
                }
            }
        }
        None
    }

    /// The files of the library that they leave that would take a cycle away.
    fn along(&self, moved: &BTreeSet<usize>, along: Along) -> BTreeSet<usize> {
        let stays = |file: &usize| !moved.contains(file) && self.files.get(*file).is_some_and(|found| found.library == self.left);
        let mut found = BTreeSet::new();
        for (index, file) in self.files.iter().enumerate() {
            match along {
                Along::Used if self.home(index, moved) == self.to => {
                    found.extend(file.named.iter().filter_map(|name| self.target(name)).filter(stays))
                }
                Along::Users if stays(&index) && file.named.iter().any(|name| self.home_of(name, moved) == self.to) => _ = found.insert(index),
                _ => {}
            }
        }
        found
    }

    /// The files given with those that must come too, until nothing refuses them: `None` when no move that one command takes would do.
    fn complete(
        &self,
        before: &BTreeMap<u32, BTreeMap<u32, usize>>,
        given: &BTreeSet<usize>,
        along: Along,
        stuck: &dyn Fn(usize) -> bool,
    ) -> Option<BTreeSet<usize>> {
        let mut moved = given.clone();
        // Each turn moves one more file at least.
        loop {
            let closed = self.close(&moved);
            if closed.hopeless || closed.moved.len() > MAX_MOVED {
                return None;
            }
            moved = closed.moved;
            if self.cycle(before, &moved).is_none() {
                return (!moved.difference(given).any(|file| stuck(*file))).then_some(moved);
            }
            let held = moved.len();
            moved.extend(self.along(&moved, along));
            if moved.len() == held {
                return None;
            }
        }
    }

    /// `library.left_behind`, with the files that would have to come too.
    fn refuse_what_stays(&self, moved: &BTreeSet<usize>, stuck: &dyn Fn(usize) -> bool) -> Result<(), CommandError> {
        let before = self.edges(&BTreeSet::new());
        let Some(why) = self.close(moved).why.or_else(|| self.cycle(&before, moved)) else { return Ok(()) };
        let ways = [Along::Used, Along::Users].into_iter().filter_map(|along| self.complete(&before, moved, along, stuck));
        let files: Vec<String> = ways
            .min_by_key(BTreeSet::len)
            .map(|all| all.difference(moved).filter_map(|file| self.files.get(*file)).map(|file| file.shown.to_owned()).collect())
            .unwrap_or_default();
        Err(CommandError { needs: Some(Box::new(Needs { files })), ..CommandError::of("library.left_behind", "files", why) })
    }

    /// What a file writes after the move, and what each of its `use` lines must then find.
    fn after(&self, index: usize, moved: &BTreeSet<usize>, vanishes: bool) -> (Prefixes, Vec<(String, LibraryKey)>) {
        let mut prefixes = Prefixes::default();
        let Some(file) = self.files.get(index) else { return (prefixes, Vec::new()) };
        let (is_moved, from) = (moved.contains(&index), self.home(index, moved));
        let mut called: HashMap<u32, Option<String>> = HashMap::new();
        let mut name_for = |to: u32| called.entry(to).or_insert_with(|| self.called(index, from, to)).clone();
        // The libraries that the names go through after the move, and those that a changed name brings.
        let (mut needed, mut brought) = (HashSet::new(), BTreeMap::new());
        for written in &file.written {
            let now = &written.through;
            let to = self.home_of(written, moved);
            let after = if to == from {
                String::new()
            } else if self.is_ours(to) && (is_moved || to != written.library) {
                name_for(to).unwrap_or_else(|| now.clone())
            } else {
                now.clone()
            };
            if after != *now {
                prefixes.paths.insert(written.id, (written.prefix, after.clone()));
                if !after.is_empty() {
                    brought.insert(after.clone(), to);
                }
            }
            needed.insert(after);
        }
        let mut uses = Vec::new();
        for (name, target) in &file.uses {
            let Some(target) = *target else { continue };
            let after = if target == from && is_moved {
                None
            } else if is_moved && self.is_ours(target) {
                Some(name_for(target).unwrap_or_else(|| name.clone()))
            } else {
                Some(name.clone())
            };
            let was_needed = file.through.contains(name);
            let after = after.filter(|after| if was_needed { needed.contains(after) } else { !(vanishes && target == self.left) });
            if let Some(after) = &after {
                uses.push((after.clone(), self.key(target)));
            }
            if after.as_ref() != Some(name) {
                prefixes.uses.insert(name.clone(), after);
            }
        }
        let present: HashSet<String> = uses.iter().map(|(name, _)| name.clone()).collect();
        for (name, library) in brought {
            if !present.contains(&name) {
                uses.push((name.clone(), self.key(library)));
                prefixes.added.push(name);
            }
        }
        (prefixes, uses)
    }

    fn key(&self, library: u32) -> LibraryKey {
        (self.is_ours(library), self.folder(library).to_owned())
    }

    /// What the names of a file mean after the move.
    fn meant(&self, file: usize, moved: &BTreeSet<usize>) -> Vec<(LibraryKey, String)> {
        let written = self.files.get(file).into_iter().flat_map(|file| &file.written).filter(|written| written.declared);
        let mut meant: Vec<_> =
            written.map(|written| (self.key(self.home_of(written, moved)), self.names.resolve(written.name).to_owned())).collect();
        meant.sort_unstable();
        meant
    }
}

impl<'c> FileNames<'c> {
    fn of(checked: &Checked, names: &Interner, file: &'c CheckedFile, written: Vec<Written>) -> FileNames<'c> {
        let imports = checked.libraries.get(file.library as usize).map(|library| &library.imports);
        let uses = file.file.uses.iter().map(|line| {
            let name = line.path.segments().map(|segment| names.resolve(segment)).collect::<Vec<_>>().join(".");
            let target = imports.and_then(|imports| imports.get(&name)).copied();
            (name, target)
        });
        let through = written.iter().map(|written| written.through.clone()).collect();
        let mut seen = HashSet::new();
        let named = written.iter().filter(|written| seen.insert((written.library, written.name, written.declared))).cloned().collect();
        FileNames { named, shown: &file.shown, library: file.library, uses: uses.collect(), written, through }
    }
}

fn key_of(library: &DeclaredLibrary) -> LibraryKey {
    (library.checked, library.name.clone())
}

/// Checks the project as it would be, and refuses the move when a file would get a diagnostic that it did not have, when a `use` would
/// find another library, or when a name would mean something else. `new_library`: the name of the one that the move makes, which another name mends when it is
/// what is taken.
fn judge_after(
    session: &Session,
    changes: &[Change],
    expected: &HashMap<String, Expected>,
    renamed: &[Renamed],
    new_library: Option<&str>,
) -> Result<(), CommandError> {
    let compared = Compared::of(session, changes)?;
    let old_name: HashMap<&str, &str> = renamed.iter().map(|moved| (moved.to_file.as_str(), moved.from_file.as_str())).collect();
    // A cycle is said once, on its first file: the plan of the move told already whether one is new.
    let new = compared.new_ones(session, |file| old_name.get(file).map(|old| (*old).to_owned()))?;
    // The message of a diagnostic quotes the name that is taken.
    let quotes = |text: &str| new_library.is_some_and(|called| called.split('.').any(|name| text.contains(&format!("`{name}`"))));
    let named_by = |is_new: bool| if is_new { "folder" } else { "files" };
    let mut other = None;
    for diagnostic in new.into_iter().filter(|diagnostic| diagnostic.code() != Code::Lc2021) {
        let why = format!("in `{}`, {}", diagnostic.file, diagnostic.message);
        match diagnostic.code() {
            Code::Lc2013 | Code::Lc2014 | Code::Lc2022 => return Err(CommandError::of("name.taken", named_by(quotes(&diagnostic.message)), why)),
            Code::Lc2004 => return Err(CommandError::of("library.missing", "files", why)),
            code => _ = other.get_or_insert_with(|| format!("the move would give a new `{}`: {why}", code.as_str())),
        }
    }
    let Some((after, names)) = compared.after.checked.first() else {
        return Err(CommandError::internal("the project after the move was not checked"));
    };
    for (file, written) in after.files.iter().zip(after.written(names)) {
        let Some(wanted) = expected.get(&file.shown) else { continue };
        let own = after.libraries.get(file.library as usize);
        for (name, library) in &wanted.uses {
            let found = own.and_then(|own| own.imports.get(name)).and_then(|found| after.libraries.get(*found as usize));
            if !found.is_some_and(|found| key_of(found) == *library) {
                let message = format!("`{name}` would name another library in `{}` than the one that it uses", file.shown);
                return Err(CommandError::of("name.taken", named_by(new_library == Some(name.as_str())), message));
            }
        }
        let mut meant: Vec<(LibraryKey, String)> = written
            .iter()
            .filter(|written| written.declared)
            .filter_map(|written| Some((key_of(after.libraries.get(written.library as usize)?), names.resolve(written.name).to_owned())))
            .collect();
        meant.sort_unstable();
        // Both are sorted. A name that meant nothing may mean something now: what arrives is what it lacked.
        let mut meant = meant.iter();
        if let Some((_, lost)) = wanted.names.iter().find(|wanted| !meant.any(|name| name == *wanted)) {
            let message = format!("in `{}`, `{lost}` would mean something else after the move: a name there hides it", file.shown);
            return Err(CommandError::of("name.taken", "files", message));
        }
    }
    other.map_or(Ok(()), |why| Err(CommandError::of("params.invalid", "files", why)))
}
