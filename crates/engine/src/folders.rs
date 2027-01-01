//! A check of folders as `labcraft-cli check` makes it (`docs/cli.md`, section 3): every folder given, walked within
//! the bounds of a library, its libraries found by the rules of section 3, among them those of `--lib-path`. The logic
//! stays in `labcraft-check`; here are the folders, the files and the libraries, through the [`Workspace`].

use std::borrow::Cow;
use std::cell::RefCell;
use std::collections::{BTreeMap, HashSet};
use std::ffi::OsString;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use labcraft_check::{
    Checked, Content, DependencyReport, Found as FoundLibrary, Holder, Libraries, LibrarySource, Linked, Origin, SourceFile, check, check_for_run,
};
use labcraft_types::{CheckCounts, Code, Diagnostic, Interner, Limits, Report, Severity, normalize};

use crate::kept::Seen;
use crate::linked::Links;
use crate::panics::last_panic;
use crate::shipped::Shipped;
use crate::walk::{self, ContentStamp, Found, Refused, Walked, io_text, read_manifest, read_program, read_program_stamped, shown_of, slashed};
use crate::workspace::{Kind, Workspace};

/// What to check, and where to look for libraries.
pub struct Folders<'a> {
    pub folders: &'a [PathBuf],
    pub lib_paths: &'a [PathBuf],
    /// What paths are shown from: the current folder of the command line, the root of a project.
    pub current: Option<PathBuf>,
    pub limits: &'a Limits,
}

/// A check of folders, and what a session keeps of it.
pub struct FoldersChecked {
    pub report: Report,
    pub counts: CheckCounts,
    /// What `check` found in each folder that read, with the names it interned.
    pub checked: Vec<(Checked, Interner)>,
    /// What the check read and found, as a session compares it later (`kept`).
    pub seen: Seen,
}

/// Checks the folders: the report of every one, and what they hold, counted.
pub fn check_folders(ws: &dyn Workspace, shipped: &Shipped, given: &Folders<'_>) -> (Report, CheckCounts) {
    let checked = check_folders_keeping(ws, shipped, given, false, false);
    (checked.report, checked.counts)
}

/// As [`check_folders`], keeping what `check` found when `keep` is true, and noting what it saw when `stamp` is.
pub fn check_folders_keeping(ws: &dyn Workspace, shipped: &Shipped, given: &Folders<'_>, keep: bool, stamp: bool) -> FoldersChecked {
    let purpose = Purpose { keep, stamp, for_run: false };
    let checks = check_roots(ws, shipped, given.folders, given.lib_paths, given.current.as_deref(), given.limits, purpose);
    FoldersChecked { report: checks.report, counts: checks.counts, checked: checks.checked, seen: checks.seen }
}

/// What a run checks before it is lowered (`docs/cli.md`, 6.1): the folder, as `library.check` checks it, and the bodies of
/// every library it uses (`check::check_for_run`).
pub struct RunChecked {
    /// The report of the folder, what its walk and its dependencies said included; the bodies of the dependencies stay in
    /// `Checked::bodies`, for the run that reaches them.
    pub report: Report,
    pub counts: CheckCounts,
    /// `None` when the folder holds nothing to check, or `check` met a bug, which the report says.
    pub checked: Option<(Checked, Interner)>,
    /// The SHA-256 of the bytes of each file of the folder that read, by how reports show it, for the first line of a
    /// trace (commands.md 8).
    pub hashes: Vec<(String, String)>,
}

/// Checks one folder for a run, its paths shown from `current`.
pub fn check_folder_for_run(
    ws: &dyn Workspace,
    shipped: &Shipped,
    folder: &Path,
    lib_paths: &[PathBuf],
    current: &Path,
    limits: &Limits,
) -> RunChecked {
    let purpose = Purpose { keep: true, stamp: false, for_run: true };
    let mut checks = check_roots(ws, shipped, &[folder.to_path_buf()], lib_paths, Some(current), limits, purpose);
    RunChecked { report: checks.report, counts: checks.counts, checked: checks.checked.pop(), hashes: checks.hashes }
}

/// What a check of folders is for.
#[derive(Clone, Copy)]
struct Purpose {
    /// Keep what `check` found.
    keep: bool,
    /// Note what the check read and found, for a session that compares it later.
    stamp: bool,
    /// Check the bodies of every library used too (`check::check_for_run`), and hash the files of the folder.
    for_run: bool,
}

/// What [`check_roots`] gives, for either purpose.
struct Checks {
    report: Report,
    counts: CheckCounts,
    checked: Vec<(Checked, Interner)>,
    seen: Seen,
    hashes: Vec<(String, String)>,
}

/// The one way a folder is checked, for `library.check` and for `run.start`: every folder given walked, its libraries
/// found, each root checked, and the reports, the counts and the dependencies merged.
fn check_roots(
    ws: &dyn Workspace,
    shipped: &Shipped,
    folders: &[PathBuf],
    lib_paths: &[PathBuf],
    current: Option<&Path>,
    limits: &Limits,
    purpose: Purpose,
) -> Checks {
    // Every folder given is walked, so that naming one never loses what naming it alone would keep; each file then
    // belongs to the outermost of them.
    let mut walked = walk::walk(ws, folders, current, limits);
    let seen = RefCell::new(Seen::of_walk(&walked));
    // What a walk could not read, a dependency in the same place cannot either, and it is said once.
    let mut reported: HashSet<String> =
        walked.report.diagnostics().iter().filter(|diagnostic| diagnostic.code() == Code::Lc0001).map(|diagnostic| diagnostic.file.clone()).collect();
    // Only a library of a `--lib-path` or of `dependencies` is compared with it.
    let in_the_walk: HashSet<PathBuf> = if lib_paths.is_empty() && walked.manifests.is_empty() { HashSet::new() } else { walked.reached().collect() };
    let mut report = std::mem::replace(&mut walked.report, Report::for_limits(limits));
    let roots = roots(ws, folders, current);
    let lib_paths = readable_lib_paths(ws, folders, lib_paths, current, &mut report);
    seen.borrow_mut().lib_paths.clone_from(&lib_paths);
    let stamped = purpose.stamp.then_some(&seen);
    // For a run, the files and manifests of the libraries found under `lib_paths`, hashed from what `check` reads, once.
    let hashed = purpose.for_run.then(|| RefCell::new(Hashed::default()));
    let host =
        Host { ws, shipped, lib_paths: &lib_paths, in_the_walk: &in_the_walk, current, limits, seen: stamped, hashes: hashed.as_ref(), links: None };
    let mut counts = CheckCounts::default();
    let mut kept = Vec::new();
    let mut hashes = Vec::new();
    for root in &roots {
        let Some(source) = library_of(ws, &root.real, &root.shown, &mut walked, limits, stamped) else { continue };
        if purpose.for_run {
            hash_files(&source, &mut hashes, true);
        }
        let (folder_report, folder_counts, dependencies, checked) = check_folder(source, &host, limits, &root.shown, purpose.for_run);
        if let (true, Some(checked)) = (purpose.keep, checked) {
            kept.push(checked);
        }
        report.merge(folder_report);
        counts += folder_counts;
        for DependencyReport { shown, linked, report: dependency } in dependencies {
            // `<linked>/meas` is one library in each folder given, and maybe not the same one: told apart by what it says.
            let place = if linked { format!("{shown}\n{}", said(&dependency)) } else { shown };
            if reported.insert(place) {
                report.merge(dependency);
            }
        }
    }
    if let Some(hashed) = hashed {
        let mut known: HashSet<String> = hashes.iter().map(|(file, _)| file.clone()).collect();
        // A library and its sub-library can both be found: each name once.
        hashes.extend(hashed.into_inner().files.into_iter().filter(|(file, _)| known.insert(file.clone())));
    }
    Checks { report, counts, checked: kept, seen: seen.into_inner(), hashes }
}

/// What a report says, in one text, to know it again.
fn said(report: &Report) -> String {
    let lines = report.diagnostics().iter().map(|found| format!("{} {} {:?} {}", found.code().as_str(), found.file, found.span, found.message));
    lines.collect::<Vec<_>>().join("\n")
}

/// What a run hashes of the libraries found under `lib_paths` and by `dependencies`: each library once, however often it is looked up.
#[derive(Default)]
pub struct Hashed {
    files: Vec<(String, String)>,
    libraries: HashSet<String>,
}

/// The SHA-256 of each file of `source` and of its sub-libraries, by its shown name, and of their manifests when
/// `manifests` (a run lists them, commands.md 8; a drawing compares only the files it draws).
pub(crate) fn hash_files(source: &LibrarySource, hashes: &mut Vec<(String, String)>, manifests: bool) {
    let mut pending = vec![source];
    while let Some(library) = pending.pop() {
        for file in &library.files {
            if let Some(bytes) = file.content.bytes() {
                hashes.push((file.shown.clone(), labcraft_trace::sha256_hex(bytes)));
            }
        }
        // The manifest of the library, when it has one that read: it changes what a run does (`always`, `resources`).
        if let (true, Some(Ok(text))) = (manifests, &library.manifest) {
            hashes.push((labcraft_check::manifest::shown(&library.shown), labcraft_trace::sha256_hex(text.as_bytes())));
        }
        pending.extend(&library.sub_libraries);
    }
}

/// A folder given with nothing around it among those given. One inside another is one of its sub-libraries.
pub struct Root {
    pub real: PathBuf,
    pub shown: String,
}

pub fn roots(ws: &dyn Workspace, folders: &[PathBuf], current: Option<&Path>) -> Vec<Root> {
    let current = current.and_then(|current| ws.canonicalize(current).ok());
    let mut known: Vec<Root> = folders
        .iter()
        .filter_map(|folder| {
            let real = ws.canonicalize(folder).ok()?;
            let shown = shown_of(ws, folder, Some(&real), current.as_deref());
            Some(Root { real, shown })
        })
        .collect();
    known.sort_by(|a, b| (&a.real, &a.shown).cmp(&(&b.real, &b.shown)));
    let mut kept: Vec<Root> = Vec::new();
    for root in known {
        if !kept.iter().any(|outer| root.real.starts_with(&outer.real)) {
            kept.push(root);
        }
    }
    kept
}

/// A `--lib-path` that cannot be listed is reported once, and is no place to look for a library: it must not hide the
/// next one, nor those shipped. One that also names a folder given has been reported by the walk.
pub fn readable_lib_paths(
    ws: &dyn Workspace,
    folders: &[PathBuf],
    lib_paths: &[PathBuf],
    current: Option<&Path>,
    report: &mut Report,
) -> Vec<PathBuf> {
    let canonical_current = current.and_then(|current| ws.canonicalize(current).ok());
    let shown = |path: &Path| shown_of(ws, path, ws.canonicalize(path).ok().as_deref(), canonical_current.as_deref());
    let mut said: HashSet<String> = folders.iter().map(|folder| shown(folder)).collect();
    let mut places = HashSet::new();
    let mut readable = Vec::new();
    for path in lib_paths {
        match ws.read_dir(path, &mut |_| {}) {
            Ok(()) => {
                if places.insert(ws.canonicalize(path).unwrap_or_else(|_| path.clone())) {
                    readable.push(path.clone());
                }
            }
            Err(error) => {
                if said.insert(shown(path)) {
                    report.push(Diagnostic::new(Code::Lc0001, format!("cannot read this path: {}", io_text(&error)), shown(path)));
                }
            }
        }
    }
    readable
}

/// The files that the walk found under this folder, in the shape of its folders.
/// The files read are noted in `seen`, with what each read saw.
pub fn library_of(
    ws: &dyn Workspace,
    real: &Path,
    shown: &str,
    walked: &mut Walked,
    limits: &Limits,
    seen: Option<&RefCell<Seen>>,
) -> Option<LibrarySource> {
    let (mine, others): (Vec<Found>, Vec<Found>) = std::mem::take(&mut walked.files).into_iter().partition(|found| found.path.starts_with(real));
    walked.files = others;
    let (refused, others): (Vec<Refused>, Vec<Refused>) =
        std::mem::take(&mut walked.refused).into_iter().partition(|refused| refused.path.starts_with(real));
    walked.refused = others;
    let (manifests, others): (Vec<PathBuf>, Vec<PathBuf>) =
        std::mem::take(&mut walked.manifests).into_iter().partition(|folder| folder.starts_with(real));
    walked.manifests = others;
    if mine.is_empty() && refused.is_empty() && manifests.is_empty() {
        return None;
    }
    let mut tree = Tree::default();
    let mut report = Report::for_limits(limits);
    for found in mine {
        // Only a session that keeps the check needs what each read saw; the command line reads alone.
        let read = match seen {
            Some(seen) => {
                let (read, stamp) = read_program_stamped(ws, &found.path, limits);
                seen.borrow_mut().contents.insert(found.path.clone(), stamp);
                read
            }
            None => read_program(ws, &found.path, limits),
        };
        let content = match read {
            Ok(bytes) => Content::Bytes(Cow::Owned(bytes)),
            Err((code, message)) => {
                report.push(Diagnostic::new(code, message, found.shown.as_str()));
                Content::Unread
            }
        };
        tree.insert(found.path.strip_prefix(real).ok(), SourceFile { shown: found.shown, content });
    }
    for refused in refused {
        tree.insert(refused.path.strip_prefix(real).ok(), SourceFile { shown: refused.shown, content: Content::Unread });
    }
    for folder in manifests {
        tree.at(folder.strip_prefix(real).ok()).has_a_manifest = true;
    }
    let mut stamps = Vec::new();
    let mut manifests = Manifests { ws, limits, stamps: seen.map(|_| &mut stamps) };
    let mut source = tree.into_source(String::new(), shown, real, &mut manifests);
    if let Some(seen) = seen {
        seen.borrow_mut().contents.extend(stamps);
    }
    source.report = report;
    Some(source)
}

/// Reads the manifest of each folder that has files of its own or a manifest, as a session reads it again (`kept`).
struct Manifests<'a, 'b> {
    ws: &'a dyn Workspace,
    limits: &'a Limits,
    stamps: Option<&'b mut Vec<(PathBuf, ContentStamp)>>,
}

impl Manifests<'_, '_> {
    /// Its text, or why it could not be read, for `check` to say.
    fn read(&mut self, folder: &Path) -> Option<Result<String, Box<str>>> {
        read_manifest(self.ws, folder, self.limits, self.stamps.as_deref_mut()).transpose().map(|read| read.map_err(Box::from))
    }
}

/// The folders under the one given. A walk stops at 32 levels, which bounds the recursion here. Folders are told apart by
/// their names on disk: two that are not Unicode can show alike, and are still two.
#[derive(Default)]
struct Tree {
    files: Vec<SourceFile>,
    has_a_manifest: bool,
    folders: BTreeMap<OsString, Tree>,
}

impl Tree {
    /// `relative` is the path of the file under this folder: a walk finds nothing else.
    fn insert(&mut self, relative: Option<&Path>, file: SourceFile) {
        self.at(relative.and_then(Path::parent)).files.push(file);
    }

    /// The folder at this path under this one.
    fn at(&mut self, relative: Option<&Path>) -> &mut Tree {
        let mut folder = self;
        for part in relative.into_iter().flat_map(Path::components) {
            folder = folder.folders.entry(part.as_os_str().to_os_string()).or_default();
        }
        folder
    }

    /// `real` is the folder on disk. A folder with neither a file of its own nor a manifest is no library.
    fn into_source(self, name: String, shown: &str, real: &Path, manifests: &mut Manifests<'_, '_>) -> LibrarySource {
        let manifest = if self.files.is_empty() && !self.has_a_manifest { None } else { manifests.read(real) };
        let sub_libraries = self
            .folders
            .into_iter()
            .map(|(sub, tree)| {
                let sub_real = real.join(&sub);
                let sub = sub.to_string_lossy().into_owned();
                let sub_shown = format!("{}/{sub}", shown.trim_end_matches('/'));
                tree.into_source(sub, &sub_shown, &sub_real, manifests)
            })
            .collect();
        LibrarySource {
            files: self.files,
            manifest,
            sub_libraries,
            place: real.to_path_buf(),
            ..LibrarySource::new(name, shown.to_owned(), Origin::Project)
        }
    }
}

/// What one folder gives: its report, its counts, what its dependencies say, and what `check` found.
type OneFolder = (Report, CheckCounts, Vec<DependencyReport>, Option<(Checked, Interner)>);

/// A panic that the crate did not catch is a bug, reported on this folder while the others go on.
fn check_folder(source: LibrarySource, host: &Host<'_>, limits: &Limits, shown: &str, for_run: bool) -> OneFolder {
    let work = || {
        let mut names = host.shipped.names();
        let check = if for_run { check_for_run } else { check };
        let mut checked = check(source, host, &mut names, limits);
        let report = std::mem::replace(&mut checked.report, Report::for_limits(limits));
        let dependencies = std::mem::take(&mut checked.dependencies);
        (report, checked.counts, dependencies, Some((checked, names)))
    };
    panic::catch_unwind(AssertUnwindSafe(work)).unwrap_or_else(|_| {
        let mut report = Report::for_limits(limits);
        report.push(Diagnostic::new(Code::Lc0099, format!("internal error, which is a bug of the tool: {}", last_panic()), shown));
        (report, CheckCounts::default(), Vec::new(), None)
    })
}

/// Rules 4 to 6 of `docs/cli.md`, section 3, and the name that a library gives itself.
pub struct Host<'a> {
    pub ws: &'a dyn Workspace,
    pub shipped: &'a Shipped,
    pub lib_paths: &'a [PathBuf],
    /// The files that a folder given has reached: they say what they have to say there.
    pub in_the_walk: &'a HashSet<PathBuf>,
    pub current: Option<&'a Path>,
    pub limits: &'a Limits,
    /// What the check looks for under `lib_paths` and by `dependencies`, and reads, for a session that keeps it.
    pub seen: Option<&'a RefCell<Seen>>,
    /// For a run: where the hashes of the files and manifests of the libraries found outside the folder are noted.
    pub hashes: Option<&'a RefCell<Hashed>>,
    /// For the window: what the check finds of the libraries of `dependencies`, and who follows their folders.
    pub links: Option<&'a Links<'a>>,
}

impl Libraries for Host<'_> {
    fn find(&self, name: &str, by: Origin) -> FoundLibrary {
        if by == Origin::Project {
            if let Some(seen) = self.seen {
                let missing = !seen.borrow().libraries.contains_key(name);
                if missing {
                    let (found, stamps) = crate::kept::look_for(self.ws, self.lib_paths, name, self.current, self.limits);
                    let mut seen = seen.borrow_mut();
                    seen.libraries.insert(name.to_owned(), found);
                    seen.contents.extend(stamps);
                }
            }
            for lib_path in self.lib_paths {
                match self.in_a_lib_path(lib_path, name) {
                    FoundLibrary::NotFound => {}
                    found => return found,
                }
            }
        }
        self.shipped.source(name).map_or(FoundLibrary::NotFound, |source| FoundLibrary::Library(Box::new(source)))
    }

    fn under(&self, place: &Path, rest: &[&str], shown: &str) -> FoundLibrary {
        let key = Under { place: place.to_path_buf(), rest: rest.join("."), shown: shown.to_owned() };
        if let Some(seen) = self.seen {
            let missing = !seen.borrow().under.contains_key(&key);
            if missing {
                let (found, stamps) = crate::kept::look_under(self.ws, &key, self.limits);
                let mut seen = seen.borrow_mut();
                seen.under.insert(key.clone(), found);
                seen.contents.extend(stamps);
            }
        }
        let folder = match key.folder(self.ws) {
            Ok(Some(folder)) => folder,
            Ok(None) => return FoundLibrary::NotFound,
            Err(diagnostic) => return FoundLibrary::Unreadable(diagnostic),
        };
        let shown_at = |at: &Path| key.shown_at(at);
        let walked = walk::walk_as(self.ws, &folder, &shown_at(&folder), self.limits);
        let found = self.library_in(&folder, rest.len(), walked, &shown_at);
        if let Some(links) = self.links {
            links.reads(&shown_at(&folder), if let FoundLibrary::Library(source) = &found { Some(source) } else { None });
        }
        found
    }

    fn linked(&self, place: &Path, path: &str) -> Linked {
        let found = linked_folder(self.ws, place, path, self.current);
        if let Some(seen) = self.seen {
            seen.borrow_mut().links.insert((place.to_path_buf(), path.to_owned()), found.clone());
        }
        if let Some(links) = self.links {
            links.leads(place, path, found.as_deref().ok());
        }
        match found {
            Ok(folder) => {
                let leads_to = format!("`{}`", plain(&folder));
                Linked::Folder { place: folder, leads_to }
            }
            Err(why) => Linked::Nowhere(why),
        }
    }

    fn last_panic(&self) -> Option<String> {
        Some(last_panic())
    }

    fn known(&self, by: Origin) -> Vec<String> {
        let mut names: Vec<String> = self.shipped.libraries().iter().map(|library| library.name.to_owned()).collect();
        if by == Origin::Project {
            let mut remaining = 256_usize;
            for lib_path in self.lib_paths {
                collect_known_libraries(self.ws, lib_path, String::new(), 0, &mut names, &mut remaining);
            }
        }
        names
    }
}

/// Bounded scan of a `--lib-path` folder for libraries that `use` can name, for `LC2004` suggestions.
fn collect_known_libraries(ws: &dyn Workspace, folder: &Path, prefix: String, depth: usize, out: &mut Vec<String>, remaining: &mut usize) {
    if depth >= 4 || *remaining == 0 {
        return;
    }
    let mut sub_folders: Vec<(String, PathBuf)> = Vec::new();
    let mut has_program = false;
    let _ = ws.read_dir(folder, &mut |entry| {
        let Ok(entry) = entry else { return };
        let Ok(kind) = entry.kind else { return };
        let text = entry.name.to_string_lossy();
        match kind {
            Kind::File if text.ends_with(".lcf") || text.ends_with(".lct") => has_program = true,
            Kind::Folder if !text.starts_with('.') && !text.contains('.') => {
                let segment = normalize(&text).into_owned();
                let next = if prefix.is_empty() { segment } else { format!("{prefix}.{segment}") };
                sub_folders.push((next, folder.join(&entry.name)));
            }
            _ => {}
        }
    });
    if !prefix.is_empty() && has_program {
        out.push(prefix);
    }
    sub_folders.sort_by(|(a, _), (b, _)| a.cmp(b));
    for (next, path) in sub_folders {
        if *remaining == 0 {
            break;
        }
        *remaining -= 1;
        collect_known_libraries(ws, &path, next, depth + 1, out, remaining);
    }
}

/// A library looked for down from a folder outside the one given ([`Libraries::under`]).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Under {
    pub place: PathBuf,
    /// The names of the folders down from `place`, separated by `.`; empty for `place` itself.
    pub rest: String,
    /// How reports name `place`.
    pub shown: String,
}

impl Under {
    /// Its folder, `None` when there is none; or why it cannot be told, on a path that reports can show.
    pub fn folder(&self, ws: &dyn Workspace) -> Result<Option<PathBuf>, Box<Diagnostic>> {
        if self.rest.is_empty() {
            return Ok(Some(self.place.clone()));
        }
        locate(ws, &self.place, &self.rest).map_err(|mut diagnostic| {
            diagnostic.file.clone_from(&self.shown);
            diagnostic
        })
    }

    /// How reports name a folder below `place`.
    pub fn shown_at(&self, folder: &Path) -> String {
        match folder.strip_prefix(&self.place) {
            Ok(below) if !below.as_os_str().is_empty() => match self.shown.as_str() {
                "." => slashed(below),
                shown => format!("{}/{}", shown.trim_end_matches('/'), slashed(below)),
            },
            _ => self.shown.clone(),
        }
    }
}

/// The folder where the `path` of an entry of `dependencies` leads from `place`, a folder without links (spec 4.3), or why
/// there is none: the reason before the paths, since a report cuts a long message. Names are compared as [`locate`] compares them, and a link is not followed. In the WASM build, nothing is read
/// outside `current`, the project.
pub fn linked_folder(ws: &dyn Workspace, place: &Path, path: &str, current: Option<&Path>) -> Result<PathBuf, String> {
    let page = current.filter(|_| cfg!(target_arch = "wasm32")).and_then(|current| ws.canonicalize(current).ok());
    linked_within(ws, place, path, page.as_deref())
}

/// Where the whole `path` leads from `place`, whatever is there, with the only folder that can be read, if there is one.
pub fn leads_to(place: &Path, path: &str, page: Option<&Path>) -> Result<PathBuf, String> {
    let mut leads_to = place.to_path_buf();
    for part in path.split('/').filter(|part| !matches!(*part, "" | ".")) {
        if part != ".." {
            leads_to.push(part);
        } else if !leads_to.pop() {
            return Err("it goes above the top of the disk".to_owned());
        }
        if page.is_some_and(|page| !leads_to.starts_with(page)) {
            return Err(
                "nothing outside the project can be read here, as on the web page: in the desktop app, copy the library into the project".to_owned()
            );
        }
    }
    Ok(leads_to)
}

/// [`linked_folder`], with the only folder that can be read, if there is one.
fn linked_within(ws: &dyn Workspace, place: &Path, path: &str, page: Option<&Path>) -> Result<PathBuf, String> {
    let leads_to = plain(&leads_to(place, path, page)?);
    let mut folder = place.to_path_buf();
    for part in path.split('/').filter(|part| !matches!(*part, "" | ".")) {
        if part == ".." {
            folder.pop();
            continue;
        }
        folder = match named_in(ws, &folder, &normalize(part)) {
            Err(error) => {
                return Err(format!("a folder on the way cannot be read, {}: `{}`; it leads to `{leads_to}`", io_text(&error), plain(&folder)));
            }
            Ok(Some((next, Kind::Folder))) => next,
            Ok(Some((link, Kind::Link))) => {
                return Err(format!("a symbolic link is on the way, and is not followed: `{}`; it leads to `{leads_to}`", plain(&link)));
            }
            Ok(_) => return Err(format!("there is no folder where it leads, `{leads_to}`")),
        };
    }
    Ok(folder)
}

/// A path as a person writes it: with `/`, and without the mark of a long path of Windows.
fn plain(path: &Path) -> String {
    slashed(&labcraft_runtime::io::plain(path))
}

/// The text of a manifest, or why it cannot be read ([`LibrarySource::manifest`]).
type ManifestText = Result<String, Box<str>>;

/// The manifests of the folders between a library, `segments` names down from where it was looked for, and that place: the
/// nearest first, as [`Manifests`] reads them.
pub fn holders(
    ws: &dyn Workspace,
    real: &Path,
    segments: usize,
    limits: &Limits,
    mut stamps: Option<&mut Vec<(PathBuf, ContentStamp)>>,
) -> Vec<(PathBuf, Option<ManifestText>)> {
    let between = real.ancestors().skip(1).take(segments.saturating_sub(1));
    between
        .map(|folder| {
            let read = read_manifest(ws, folder, limits, stamps.as_deref_mut()).transpose().map(|read| read.map_err(Box::from));
            (folder.to_path_buf(), read)
        })
        .collect()
}

impl Host<'_> {
    fn in_a_lib_path(&self, lib_path: &Path, name: &str) -> FoundLibrary {
        let folder = match locate(self.ws, lib_path, name) {
            Ok(Some(folder)) => folder,
            Ok(None) => return FoundLibrary::NotFound,
            Err(diagnostic) => return FoundLibrary::Unreadable(diagnostic),
        };
        let current = self.current.and_then(|current| self.ws.canonicalize(current).ok());
        let real = match self.ws.canonicalize(&folder) {
            Ok(real) => real,
            Err(error) => {
                let message = format!("cannot read this path: {}", io_text(&error));
                return FoundLibrary::Unreadable(Box::new(Diagnostic::new(
                    Code::Lc0001,
                    message,
                    shown_of(self.ws, &folder, None, current.as_deref()),
                )));
            }
        };
        let walked = walk::walk_alone(self.ws, &folder, self.current, self.limits);
        self.library_in(&real, name.split('.').count(), walked, &|at| shown_of(self.ws, at, Some(at), current.as_deref()))
    }

    /// The library that `walked` reached in `real`, a folder without links, `segments` names down from where it was looked for.
    fn library_in(&self, real: &Path, segments: usize, mut walked: Walked, shown_at: &dyn Fn(&Path) -> String) -> FoundLibrary {
        let shown = shown_at(real);
        let reached: Vec<PathBuf> = walked.reached().collect();
        let checked_elsewhere = !reached.is_empty() && reached.iter().all(|path| self.in_the_walk.contains(path));
        let Some(mut source) = library_of(self.ws, real, &shown, &mut walked, self.limits, self.seen) else {
            // Nothing to read: not this library, unless the folder would not say what it holds. The list can be cut,
            // and this diagnostic is what makes the error count.
            let failure = walked.report.diagnostics().iter().find(|diagnostic| diagnostic.severity() == Severity::Error);
            return match failure {
                Some(diagnostic) => FoundLibrary::Unreadable(Box::new(diagnostic.clone())),
                None if walked.report.errors() > 0 => FoundLibrary::Unreadable(Box::new(unreadable_folder(&shown))),
                None => FoundLibrary::NotFound,
            };
        };
        if let Some(hashed) = self.hashes {
            let hashed = &mut *hashed.borrow_mut();
            if hashed.libraries.insert(source.shown.clone()) {
                hash_files(&source, &mut hashed.files, true);
            }
        }
        source.report.merge(walked.report);
        source.checked_elsewhere = checked_elsewhere;
        source.holders = holders(self.ws, real, segments, self.limits, None)
            .into_iter()
            .map(|(place, manifest)| Holder { shown: shown_at(&place), place, manifest })
            .collect();
        FoundLibrary::Library(Box::new(source))
    }
}

fn unreadable_folder(shown: &str) -> Diagnostic {
    Diagnostic::new(Code::Lc0001, "cannot read this path", shown)
}

/// The folder of a library under a `--lib-path`. Names are compared normalized and exactly (R-20), even on a file system
/// that ignores case, so each level is listed rather than asked for. A link is not followed, as in any walk.
pub fn locate(ws: &dyn Workspace, lib_path: &Path, name: &str) -> Result<Option<PathBuf>, Box<Diagnostic>> {
    let mut folder = lib_path.to_path_buf();
    for segment in name.split('.') {
        folder = match named_in(ws, &folder, segment) {
            Err(error) => return Err(unreadable(&folder, &error)),
            Ok(Some((next, Kind::Folder))) => next,
            Ok(_) => return Ok(None),
        };
    }
    Ok(Some(folder))
}

/// The folder of `folder` that this name names, normalized, or the link when no folder does; none when neither does, or when
/// `folder` is not there.
fn named_in(ws: &dyn Workspace, folder: &Path, name: &str) -> std::io::Result<Option<(PathBuf, Kind)>> {
    let mut found = Vec::new();
    let mut failed = None;
    let listed = ws.read_dir(folder, &mut |entry| match entry {
        Ok(entry) => {
            if let Ok(kind @ (Kind::Folder | Kind::Link)) = entry.kind
                && normalize(&entry.name.to_string_lossy()) == name
            {
                found.push((kind == Kind::Link, folder.join(&entry.name), kind));
            }
        }
        Err(error) => {
            failed.get_or_insert(error);
        }
    });
    match listed {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        listed => listed?,
    }
    if let Some(error) = failed {
        return Err(error);
    }
    // Two spellings of one name on a file system that keeps both: the same one on every machine.
    let first = found.into_iter().min_by(|(a_link, a, _), (b_link, b, _)| (a_link, a).cmp(&(b_link, b)));
    Ok(first.map(|(_, path, kind)| (path, kind)))
}

fn unreadable(path: &Path, error: &std::io::Error) -> Box<Diagnostic> {
    Box::new(Diagnostic::new(Code::Lc0001, format!("cannot read this path: {}", io_text(error)), slashed(path)))
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::*;
    use crate::workspace::{Entry, Memory, Metadata, Read};

    /// A project whose folder `libs/helpers`, under `--lib-path libs`, cannot be listed.
    struct Unlisted(Memory);

    impl Workspace for Unlisted {
        fn canonicalize(&self, path: &Path) -> io::Result<PathBuf> {
            self.0.canonicalize(path)
        }
        fn absolute(&self, path: &Path) -> io::Result<PathBuf> {
            self.0.absolute(path)
        }
        fn current(&self) -> Option<PathBuf> {
            self.0.current()
        }
        fn metadata(&self, path: &Path) -> io::Result<Metadata> {
            self.0.metadata(path)
        }
        fn link_metadata(&self, path: &Path) -> io::Result<Metadata> {
            self.0.link_metadata(path)
        }
        fn read_dir(&self, path: &Path, each: &mut dyn FnMut(io::Result<Entry>)) -> io::Result<()> {
            if path == Path::new("/p/libs/helpers") {
                return Err(io::Error::new(io::ErrorKind::PermissionDenied, "not listed"));
            }
            self.0.read_dir(path, each)
        }
        fn read(&self, path: &Path, max: u64) -> io::Result<Read> {
            self.0.read(path, max)
        }
        fn write(&self, path: &Path, bytes: &[u8]) -> io::Result<()> {
            self.0.write(path, bytes)
        }
        fn create_folders(&self, path: &Path) -> io::Result<()> {
            self.0.create_folders(path)
        }
        fn rename(&self, from: &Path, to: &Path) -> io::Result<()> {
            self.0.rename(from, to)
        }
        fn remove_file(&self, path: &Path) -> io::Result<()> {
            self.0.remove_file(path)
        }
    }

    #[test]
    fn a_path_of_dependencies_leads_where_it_says_or_says_why_not() {
        let memory = Memory::new();
        memory.put("/w/a/meas/f.lcf", "");
        memory.put("/w/b/labcraft.toml", "");
        memory.put("/w/file", "");
        let place = Path::new("/w/b");
        let leads = |path: &str| linked_within(&memory, place, path, None);
        assert_eq!(leads("../a/meas"), Ok(PathBuf::from("/w/a/meas")));
        assert_eq!(leads("./../b/..//a/./meas/"), Ok(PathBuf::from("/w/a/meas")));
        assert_eq!(leads("."), Ok(PathBuf::from("/w/b")));
        assert_eq!(leads("../nowhere/.."), Err("there is no folder where it leads, `/w`".to_owned()), "each name on the way is there");
        assert_eq!(leads("../a/dsp"), Err("there is no folder where it leads, `/w/a/dsp`".to_owned()));
        assert_eq!(leads("../file"), Err("there is no folder where it leads, `/w/file`".to_owned()));
        assert!(leads("../../../../x").is_err_and(|why| why.contains("above the top")));
        // Of the WASM build: the project alone.
        let on_the_page = |path: &str| linked_within(&memory, place, path, Some(place));
        assert!(on_the_page("../a/meas").is_err_and(|why| why.contains("web page") && why.contains("copy the library")));
        assert!(on_the_page("../b").is_err(), "even one that comes back");
        assert_eq!(on_the_page("."), Ok(PathBuf::from("/w/b")));
    }

    /// Two folders given, each with its own `meas`: `<linked>/meas` is not one library there.
    #[test]
    fn the_libraries_of_two_projects_that_bear_one_name_each_say_their_errors() {
        let memory = Memory::new();
        for (project, library) in [("p", "one"), ("q", "two"), ("r", "two")] {
            memory.put(format!("/w/{project}/f.lcf"), "labcraft 1\n\nuse meas\n\nfn f() -> () {}\n");
            memory.put(format!("/w/{project}/labcraft.toml"), format!("[dependencies]\nmeas = {{ path = \"../{library}/meas\" }}\n"));
        }
        memory.put("/w/one/meas/a.lcf", "labcraft 1\n\nfn a( {\n");
        memory.put("/w/two/meas/b.lcf", "labcraft 1\n\nfn b( {\n");
        let (roots, limits) = (["/w/p", "/w/q", "/w/r"].map(PathBuf::from), Limits::default());
        let folders = Folders { folders: &roots, lib_paths: &[], current: Some(PathBuf::from("/w")), limits: &limits };
        let (report, _) = check_folders(&memory, &Shipped::default(), &folders);
        let files: Vec<&str> = report.diagnostics().iter().map(|diagnostic| diagnostic.file.as_str()).collect();
        assert_eq!(files, ["<linked>/meas/a.lcf", "<linked>/meas/b.lcf"]);
    }

    fn unreadable(report: &Report) -> Vec<String> {
        report.diagnostics().iter().filter(|diagnostic| diagnostic.code() == Code::Lc0001).map(|diagnostic| diagnostic.file.clone()).collect()
    }

    #[test]
    fn a_run_says_an_unreadable_dependency_once_as_a_check_does() {
        let memory = Memory::new();
        memory.put("/p/uses.lcf", "labcraft 1\n\nuse helpers\n\nfn uses(x: f64) -> (y: f64) {\n    y = helpers.twice(x)\n}\n");
        memory.put("/p/libs/helpers/twice.lcf", "labcraft 1\n\nfn twice(x: f64) -> (y: f64) {\n    y = x * 2.0\n}\n");
        let ws = Unlisted(memory);
        let (root, lib_paths, limits) = (PathBuf::from("/p"), [PathBuf::from("/p/libs")], Limits::default());
        let folders = Folders { folders: std::slice::from_ref(&root), lib_paths: &lib_paths, current: Some(root.clone()), limits: &limits };
        let (checked, _) = check_folders(&ws, &Shipped::default(), &folders);
        let run = check_folder_for_run(&ws, &Shipped::default(), &root, &lib_paths, &root, &limits);
        // The walk cannot list `libs/helpers`, and the lookup of `helpers` cannot either: one place, said once.
        assert_eq!(unreadable(&checked), ["libs/helpers"]);
        assert_eq!(unreadable(&run.report), unreadable(&checked));
    }

    #[test]
    fn lc2004_suggests_shipped_and_lib_path_libraries() {
        let memory = Memory::new();
        memory.put("/p/uses.lcf", "labcraft 1\n\nuse helprs\nuse scpii\n\nfn uses() -> () {}\n");
        memory.put("/p/libs/helpers/twice.lcf", "labcraft 1\n\nfn twice(x: f64) -> (y: f64) {\n    y = x\n}\n");
        let shipped = Shipped::new(vec![crate::shipped::ShippedLibrary {
            name: "scpi",
            manifest: "name = \"scpi\"\n",
            files: vec![crate::shipped::ShippedFile { name: "query_f64.lcf", bytes: b"labcraft 1\n\nfn query_f64() -> () {}\n" }],
            simulations: Vec::new(),
        }]);
        let (root, lib_paths, limits) = (PathBuf::from("/p"), [PathBuf::from("/p/libs")], Limits::default());
        let folders = Folders { folders: std::slice::from_ref(&root), lib_paths: &lib_paths, current: Some(root.clone()), limits: &limits };
        let (checked, _) = check_folders(&memory, &shipped, &folders);
        let titles: Vec<&str> = checked
            .diagnostics()
            .iter()
            .filter(|diagnostic| diagnostic.code() == Code::Lc2004)
            .filter_map(|diagnostic| diagnostic.fixes.first().map(|fix| fix.title.as_str()))
            .collect();
        assert_eq!(titles, ["did you mean `helpers`?", "did you mean `scpi`?"]);
    }
}
