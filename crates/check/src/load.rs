//! Pass 1 (`docs/architecture.md`, section 5): `format::read` on each file, then the set of libraries through `use`,
//! with their cycles. A file that does not parse is marked, and the other files go on.

use std::any::Any;
use std::collections::{HashMap, HashSet};
use std::panic::{self, AssertUnwindSafe};
use std::sync::Arc;

use labcraft_format::{Read, read};
use labcraft_graph::{Decl, File, Id, SourceMap, TypeExpr};
use labcraft_types::{Code, Diagnostic, Frozen, Interner, Limits, Name, Related, Report, Severity, cut_text, normalize};

use crate::file_name::{case_key, kept_by_windows};
use crate::manifest::{Manifest, UserManifest, shown as manifest_shown};
use crate::mask::Mask;
use crate::primitives::PrimitiveLibrary;
use crate::{Content, DependencyReport, Found, Libraries, LibrarySource, Origin, ReadFile, SourceFile};

/// What is embedded in the tool is not the user's to limit, nor to fix: a shipped file is read with these.
fn shipped_limits() -> Limits {
    Limits::default()
}

/// Reads the files of shipped libraries, given library by library, as a check reads them, with one interner that is then
/// frozen: a check that starts from a copy of it takes them as they are read here, so that a session reads them once
/// (#431). A file whose reading panics is read again by each check, which says so on it.
pub fn read_shipped(libraries: Vec<Vec<&'static [u8]>>) -> (Frozen, Vec<Vec<Arc<ReadFile>>>) {
    let limits = shipped_limits();
    let mut names = Interner::new();
    let mut done = Vec::with_capacity(libraries.len());
    for files in libraries {
        let mut library = Vec::with_capacity(files.len());
        for bytes in files {
            library.push((bytes, last_resort(|| read(bytes, &mut names, &limits)).ok()));
        }
        done.push(library);
    }
    let names = names.freeze();
    let id = names.id();
    let files =
        done.into_iter().map(|files| files.into_iter().map(|(bytes, read)| Arc::new(ReadFile { bytes, read, names: id })).collect()).collect();
    (names, files)
}

/// `type session = opaque` (3.2).
fn is_opaque(ty: &TypeExpr, names: &Interner) -> bool {
    matches!(ty, TypeExpr::Named(named) if named.path.rest.is_empty() && named.args.is_empty() && names.resolve(named.path.first) == "opaque")
}

pub(crate) struct Library {
    /// With its segments separated by `.`: empty for the folder given.
    pub(crate) name: String,
    /// In the folder given: everything in it is checked. A dependency is read for what it declares.
    pub(crate) checked: bool,
    pub(crate) files: Vec<LoadedFile>,
    pub(crate) shown: String,
    pub(crate) origin: Origin,
    uses: Vec<LibraryUse>,
    /// The errors of a dependency, kept apart: several folders given can read one dependency.
    pub(crate) report: Report,
    pub(crate) checked_elsewhere: bool,
    /// What its manifest says, once read: all of it for a shipped library, only `always`, `atomic`, `resources` and `[mask]` for
    /// another one before M2, and nothing for a manifest that does not read.
    pub(crate) manifest: Manifest,
}

pub(crate) struct LoadedFile {
    pub(crate) shown: String,
    /// `None` when the file does not read: what it declares stays unknown.
    pub(crate) model: Option<Model>,
    /// What each of its `use` lines found, by the name of the library with `.` between segments.
    pub(crate) imports: HashMap<String, Target>,
}

pub(crate) struct Model {
    pub(crate) file: File,
    pub(crate) source_map: SourceMap,
}

/// A `use` that found a library, and where it is written.
struct LibraryUse {
    target: usize,
    file: usize,
    id: Id,
}

#[derive(Clone, Copy)]
pub(crate) enum Target {
    Primitive,
    Library(usize),
    Missing,
    /// Reported once, by the first `use` that met it.
    Unreadable,
}

/// The libraries of a run: the folder given and its sub-libraries first, then what they use. What a dependency that
/// could not be read has to say comes back apart from `report`, and so do the files of the folder given and its
/// sub-libraries left out as blocks of primitives, by their name in reports.
pub(crate) fn load(
    root: LibrarySource,
    libraries: &dyn Libraries,
    names: &mut Interner,
    limits: &Limits,
    report: &mut Report,
) -> (Vec<Library>, Vec<DependencyReport>, Vec<String>) {
    let mut loader = Loader {
        libraries,
        names,
        limits,
        report,
        loaded: Vec::new(),
        project: HashMap::new(),
        found: HashMap::new(),
        unreadable: Vec::new(),
        block_files: Vec::new(),
    };
    loader.add_root(root);
    // What a `use` finds joins the end of the list: a chain of libraries costs no stack.
    let mut next = 0;
    while next < loader.loaded.len() {
        loader.resolve_uses(next);
        next += 1;
    }
    loader.report_cycles();
    let Loader { loaded, unreadable, block_files, .. } = loader;
    (loaded, unreadable, block_files)
}

/// What the dependencies have to say, once the passes that read them are done.
pub(crate) fn dependency_reports(loaded: &mut [Library], unreadable: Vec<DependencyReport>) -> Vec<DependencyReport> {
    let mut dependencies = unreadable;
    for library in loaded.iter_mut().filter(|library| !library.checked && library.report.errors() > 0) {
        let report = std::mem::replace(&mut library.report, Report::new(0));
        dependencies.push(DependencyReport { shown: library.shown.clone(), report });
    }
    dependencies
}

struct Loader<'a> {
    libraries: &'a dyn Libraries,
    names: &'a mut Interner,
    limits: &'a Limits,
    report: &'a mut Report,
    loaded: Vec<Library>,
    /// The sub-libraries of the folder given, by their path from it, with `/` between segments: a folder can hold a `.`
    /// in its name, and is then no library that a `use` can name.
    project: HashMap<String, usize>,
    found: HashMap<(String, Origin), Target>,
    unreadable: Vec<DependencyReport>,
    /// The files of the folder given and its sub-libraries left out as blocks of primitives (spec A.1, A.2).
    block_files: Vec<String>,
}

/// What the files of one library, or of the folder given and its sub-libraries, may still take.
struct Budget {
    left: u64,
    over: bool,
}

/// A warning on a dependency is not for this run: the dependency gets it when it is itself checked. An error is, since
/// it is the cause of what follows.
fn say(sink: &mut Report, checked: bool, diagnostic: Diagnostic) {
    if checked || diagnostic.severity() == Severity::Error {
        sink.push(diagnostic);
    }
}

fn over_the_limit(limits: &Limits) -> String {
    format!("files left out: over the limit of {} bytes in a folder", limits.max_library_size)
}

impl Loader<'_> {
    /// Sub-libraries are flattened with a stack of our own: `check` does not know how deep its host walked.
    fn add_root(&mut self, root: LibrarySource) {
        let shown = root.shown.clone();
        let mut budget = Budget { left: self.limits.max_library_size, over: false };
        let mut stack = vec![(String::new(), root)];
        while let Some((path, mut source)) = stack.pop() {
            self.judge_the_folders(&source.sub_libraries);
            // In reverse, so that the first of two folders with one normalized name is the one that a `use` finds.
            for sub in std::mem::take(&mut source.sub_libraries).into_iter().rev() {
                let segment = normalize(&sub.name).into_owned();
                let sub_path = if path.is_empty() { segment } else { format!("{path}/{segment}") };
                stack.push((sub_path, sub));
            }
            let name = path.replace('/', ".");
            if let Some(index) = self.add(source, name, true, &mut budget)
                && !path.is_empty()
            {
                self.project.entry(path).or_insert(index);
            }
        }
        if budget.over {
            self.report.push(Diagnostic::new(Code::Lc0010, over_the_limit(self.limits), shown));
        }
    }

    /// The folders side by side follow R-22 as files do: none that Windows keeps for a device, and no two that only
    /// their case or their spelling tell apart. Once for each pair, on the last one, as for files.
    fn judge_the_folders(&mut self, folders: &[LibrarySource]) {
        let mut by_case: HashMap<String, Vec<&LibrarySource>> = HashMap::new();
        for folder in folders {
            let name = normalize(&folder.name);
            if kept_by_windows(&name) {
                let message = format!("Windows keeps `{}` for a device: Git for Windows refuses a folder of that name (R-22)", cut_text(&name));
                self.report.push(Diagnostic::new(Code::Lc2025, message, folder.shown.clone()));
            }
            by_case.entry(case_key(&name)).or_default().push(folder);
        }
        let mut groups: Vec<Vec<&LibrarySource>> = by_case.into_values().filter(|group| group.len() > 1).collect();
        for group in &mut groups {
            group.sort_by(|a, b| a.shown.cmp(&b.shown));
        }
        groups.sort_by(|a, b| a.first().map(|f| &f.shown).cmp(&b.first().map(|f| &f.shown)));
        for group in groups {
            let Some((last, others)) = group.split_last() else { continue };
            let message = format!(
                "the folder `{}` differs from another one beside it only by its case or its spelling: they cannot be side by side on \
                 Windows or macOS (R-22)",
                cut_text(&last.name)
            );
            let mut diagnostic = Diagnostic::new(Code::Lc2024, message, last.shown.clone());
            diagnostic.related = others
                .iter()
                .map(|other| Related { message: format!("`{}` is here", cut_text(&other.name)), file: other.shown.clone(), span: None })
                .collect();
            self.report.push(diagnostic);
        }
    }

    /// `None` for a folder without files of its own, which is no library, though its sub-folders can be.
    fn add(&mut self, source: LibrarySource, name: String, checked: bool, budget: &mut Budget) -> Option<usize> {
        let LibrarySource { name: folder, shown, files, manifest, origin, report: met, checked_elsewhere, .. } = source;
        // The blocks of the primitives (spec A.1, A.2) are no program: they say nothing here.
        let (blocks, files): (Vec<SourceFile>, Vec<SourceFile>) = files
            .into_iter()
            .partition(|file| file.content.bytes().is_some_and(|bytes| crate::primitive_blocks::is_block_file(&file.shown, bytes, self.limits)));
        if checked {
            self.block_files.extend(blocks.into_iter().map(|file| file.shown));
        }
        let mut sink = Report::for_limits(self.limits);
        if checked {
            sink.merge(met);
        } else {
            sink.merge_errors(met);
        }
        let library = if files.is_empty() {
            None
        } else {
            let files: Vec<LoadedFile> = files.into_iter().map(|file| self.read_file(file, checked, origin, budget, &mut sink)).collect();
            let read = match (origin, manifest) {
                (_, None) => Manifest::default(),
                (Origin::Shipped, Some(Ok(text))) => self.read_manifest(&text, &shown, (&name, checked), &files, &mut sink),
                (Origin::Shipped, Some(Err(why))) => {
                    sink.push(Diagnostic::new(Code::Lc0105, format!("cannot read this manifest: {why}"), manifest_shown(&shown)));
                    Manifest::default()
                }
                (Origin::Project, Some(text)) => {
                    // The folder itself: a sub-library of the folder given knows its own, which can hold a `.`, and the
                    // folder given has none; a dependency is the folder of the last segment of the `use` that found it.
                    let folder = if checked { normalize(&folder).into_owned() } else { name.rsplit('.').next().unwrap_or_default().to_owned() };
                    self.read_user_manifest(text.as_deref().map_err(|why| &**why), &shown, &folder, &files, checked, &mut sink)
                }
            };
            Some(Library {
                name,
                checked,
                files,
                shown,
                origin,
                uses: Vec::new(),
                report: Report::for_limits(self.limits),
                checked_elsewhere,
                manifest: read,
            })
        };
        match (checked, library) {
            (true, library) => {
                self.report.merge(sink);
                library.map(|library| self.push(library))
            }
            (false, Some(mut library)) => {
                library.report = sink;
                Some(self.push(library))
            }
            (false, None) => None,
        }
    }

    fn push(&mut self, library: Library) -> usize {
        self.loaded.push(library);
        self.loaded.len() - 1
    }

    fn read_file(&mut self, file: SourceFile, checked: bool, origin: Origin, budget: &mut Budget, sink: &mut Report) -> LoadedFile {
        let SourceFile { shown, content } = file;
        let Some(size) = content.bytes().map(|bytes| bytes.len() as u64) else {
            return LoadedFile { shown, model: None, imports: HashMap::new() };
        };
        if budget.over || size > budget.left {
            budget.over = true;
            return LoadedFile { shown, model: None, imports: HashMap::new() };
        }
        budget.left -= size;
        let shipped_limits = shipped_limits();
        let limits = if origin == Origin::Shipped { &shipped_limits } else { self.limits };
        let names = &mut *self.names;
        let already = match &content {
            // Its names are those of `names`: it was read as it would be here.
            Content::Read(file) if origin == Origin::Shipped && names.copied_from() == Some(file.names) => file.read.clone(),
            _ => None,
        };
        let reading = || already.unwrap_or_else(|| read(content.bytes().unwrap_or_default(), names, limits));
        let Read { file, source_map, mut report } = match last_resort(reading) {
            Ok(read) => read,
            Err(payload) => {
                let bug = self.libraries.last_panic().unwrap_or(payload);
                say(sink, checked, Diagnostic::new(Code::Lc0099, format!("internal error, which is a bug of the tool: {bug}"), shown.as_str()));
                return LoadedFile { shown, model: None, imports: HashMap::new() };
            }
        };
        report.set_file(&shown);
        if checked {
            sink.merge(report);
        } else {
            sink.merge_errors(report);
        }
        let model = file.map(|file| Model { file, source_map });
        if let Some(model) = &model {
            judge_the_kind_of_file(&shown, model, checked, sink);
        }
        LoadedFile { shown, model, imports: HashMap::new() }
    }

    /// What it says, or nothing when it does not read.
    fn read_manifest(&mut self, text: &str, shown: &str, (name, checked): (&str, bool), files: &[LoadedFile], sink: &mut Report) -> Manifest {
        let path = manifest_shown(shown);
        let manifest = match Manifest::parse(text) {
            Ok(manifest) => manifest,
            Err(why) => {
                sink.push(Diagnostic::new(Code::Lc0105, format!("cannot read this manifest: {why}"), path));
                return Manifest::default();
            }
        };
        // The name of the folder itself (cli.md 3): `sim` for the sub-library `visa.sim`.
        let own = name.rsplit('.').next().unwrap_or(name);
        if manifest.name != own {
            let message = format!("this manifest names the library `{}`, whose folder is `{own}`", manifest.name);
            sink.push(Diagnostic::new(Code::Lc0105, message, path.as_str()));
        }
        self.judge_the_marks(&manifest.always, &manifest.resources, &path, files, sink);
        Manifest { mask: self.read_mask(text, &path, checked, sink), ..manifest }
    }

    /// The `[mask]` of a manifest that reads (spec 11.3), and what it cannot say, on its lines.
    fn read_mask(&mut self, text: &str, path: &str, checked: bool, sink: &mut Report) -> Mask {
        let (mask, problems) = Mask::read(text, self.names);
        for (code, message, span) in problems {
            let mut diagnostic = Diagnostic::new(code, message, path);
            diagnostic.span = span;
            say(sink, checked, diagnostic);
        }
        mask
    }

    /// What `check` reads of the manifest of a user library (`docs/cli.md`, section 3): `name`, `always`, `atomic` and
    /// `resources`, so that a function marked `always` runs whichever rule found its library. `name` is compared with the
    /// name of the folder itself, `folder`, normalized: one folder can be `libs.visa` from the folder given and `visa`
    /// from a `--lib-path` (cli.md 3). The folder given has no name, since no `use` can name it: its manifest may say
    /// any. `text` is the error of the host when it could not read the file.
    fn read_user_manifest(
        &mut self,
        text: Result<&str, &str>,
        shown: &str,
        folder: &str,
        files: &[LoadedFile],
        checked: bool,
        sink: &mut Report,
    ) -> Manifest {
        let path = manifest_shown(shown);
        let read = match text.map_err(str::to_owned).and_then(UserManifest::parse) {
            Ok(read) => read,
            Err(why) => {
                // Only a native function can be `always`: in a library that has one, a manifest lost changes the run, and
                // a run that reaches it must not go on as if nothing was said (owner, 2026-11-19). Only a function written
                // in LabCraft that receives a resource can be `atomic`, which the types say: judged with them
                // (`Pass::judge_atomic`; owner, 2026-11-29).
                let native = files.iter().any(|file| file.model.as_ref().is_some_and(|model| matches!(model.file.decl, Decl::Extern(_))));
                let lost = format!("cannot read this manifest: {why}");
                if native {
                    let message = format!("{lost}; this library has a native function, which it may mark `always`");
                    sink.push(Diagnostic::new(Code::Lc0105, message, path));
                    return Manifest::default();
                }
                return Manifest { lost: Some(lost), ..Manifest::default() };
            }
        };
        for wrong in &read.wrong {
            sink.push(Diagnostic::new(Code::Lc0105, wrong.clone(), path.as_str()));
        }
        if let Some(named) = &read.name
            && !folder.is_empty()
            && normalize(named) != folder
        {
            let message = format!("this manifest names the library `{}`, whose folder is `{folder}`", cut_text(named));
            sink.push(Diagnostic::new(Code::Lc0105, message, path.as_str()));
        }
        self.judge_the_marks(&read.always, &read.resources, &path, files, sink);
        let mask = text.map_or_else(|_| Mask::default(), |text| self.read_mask(text, &path, checked, sink));
        Manifest { always: read.always, atomic: read.atomic, atomic_wrong: read.atomic_wrong, resources: read.resources, mask, ..Manifest::default() }
    }

    /// `always` marks native functions of the library, and `resources` names opaque types of it, each an `LC0105`
    /// otherwise.
    fn judge_the_marks(&self, always: &[String], resources: &[String], path: &str, files: &[LoadedFile], sink: &mut Report) {
        // A file that did not read has its own diagnostic, and may hold the native function named here.
        if files.iter().any(|file| file.model.is_none()) {
            return;
        }
        let native: HashSet<&str> = files
            .iter()
            .filter_map(|file| match &file.model.as_ref()?.file.decl {
                Decl::Extern(function) => Some(self.names.resolve(function.name)),
                _ => None,
            })
            .collect();
        for always in always.iter().filter(|always| !native.contains(normalize(always).as_ref())) {
            let message = format!("`always` can only mark a native function of this library, and `{}` is none (spec 7.2)", cut_text(always));
            sink.push(Diagnostic::new(Code::Lc0105, message, path));
        }
        let opaque: HashSet<&str> = files
            .iter()
            .filter_map(|file| match &file.model.as_ref()?.file.decl {
                Decl::Type(declared) if is_opaque(&declared.ty, self.names) => Some(self.names.resolve(declared.name)),
                _ => None,
            })
            .collect();
        for resource in resources.iter().filter(|resource| !opaque.contains(normalize(resource).as_ref())) {
            let message = format!("`resources` can only name an opaque type of this library, and `{}` is none (spec 8.1)", cut_text(resource));
            sink.push(Diagnostic::new(Code::Lc0105, message, path));
        }
    }

    /// The files of a library are set aside meanwhile, since what their `use` lines find joins the list of libraries.
    fn resolve_uses(&mut self, index: usize) {
        let Some(library) = self.loaded.get_mut(index) else { return };
        let (checked, origin, checked_elsewhere) = (library.checked, library.origin, library.checked_elsewhere);
        let mut files = std::mem::take(&mut library.files);
        let mut sink = std::mem::replace(&mut library.report, Report::for_limits(self.limits));
        let mut uses = Vec::new();
        for (file_index, file) in files.iter_mut().enumerate() {
            let Some(model) = &file.model else { continue };
            file.imports = self.resolve_uses_of_file(file_index, &file.shown, model, (checked, origin), &mut uses, &mut sink);
        }
        if checked {
            self.report.merge(sink);
            sink = Report::for_limits(self.limits);
        } else if checked_elsewhere {
            sink = Report::for_limits(self.limits);
        }
        if let Some(library) = self.loaded.get_mut(index) {
            library.files = files;
            library.uses = uses;
            library.report = sink;
        }
    }

    fn resolve_uses_of_file(
        &mut self,
        file_index: usize,
        shown: &str,
        model: &Model,
        from: (bool, Origin),
        uses: &mut Vec<LibraryUse>,
        sink: &mut Report,
    ) -> HashMap<String, Target> {
        let (checked, origin) = from;
        let map = &model.source_map;
        let mut imports = HashMap::new();
        let mut seen: HashMap<String, Id> = HashMap::new();
        for line in &model.file.uses {
            let segments: Vec<Name> = line.path.segments().collect();
            let name = self.joined(&segments, ".");
            if let Some(first) = seen.get(&name) {
                let mut diagnostic = at(
                    Code::Lc2020,
                    format!("`{name}` is imported twice: `labcraft-cli fmt` removes this line, unless it has a comment"),
                    shown,
                    map,
                    line.path.id,
                );
                diagnostic.related =
                    vec![Related { message: format!("`{name}` is first imported here"), file: shown.to_owned(), span: map.span(*first) }];
                say(sink, checked, diagnostic);
                continue;
            }
            seen.insert(name.clone(), line.path.id);
            let target = self.target(&segments, &name, checked, origin);
            match target {
                Target::Library(target) => uses.push(LibraryUse { target, file: file_index, id: line.path.id }),
                Target::Missing => {
                    let message = format!(
                        "unknown library `{name}`: no primitive, sub-folder of the folder given, folder of a `--lib-path` or library shipped with LabCraft has this name"
                    );
                    say(sink, checked, at(Code::Lc2004, message, shown, map, line.path.id));
                }
                Target::Primitive | Target::Unreadable => {}
            }
            imports.insert(name, target);
        }
        imports
    }

    fn joined(&self, segments: &[Name], separator: &str) -> String {
        let texts: Vec<&str> = segments.iter().map(|segment| self.names.resolve(*segment)).collect();
        texts.join(separator)
    }

    /// The rules of `docs/cli.md`, section 3, in order: the first match wins. Only what is in the folder given sees the
    /// other folders in it, so a dependency says the same whoever reads it.
    fn target(&mut self, segments: &[Name], name: &str, checked: bool, origin: Origin) -> Target {
        let primitive = PrimitiveLibrary::from_name(name);
        if primitive.is_some_and(|library| !library.gives_way()) {
            return Target::Primitive;
        }
        if checked && let Some(index) = self.project.get(&self.joined(segments, "/")) {
            return Target::Library(*index);
        }
        let key = (name.to_owned(), origin);
        if let Some(target) = self.found.get(&key) {
            return *target;
        }
        let target = match self.find(name, origin) {
            // A primitive added after M0 ranks with the libraries shipped with LabCraft, after the folders (rule 1).
            Target::Missing if primitive.is_some() => Target::Primitive,
            target => target,
        };
        self.found.insert(key, target);
        target
    }

    fn find(&mut self, name: &str, by: Origin) -> Target {
        match self.libraries.find(name, by) {
            Found::NotFound => Target::Missing,
            Found::Unreadable(diagnostic) => {
                let mut report = Report::for_limits(self.limits);
                let shown = diagnostic.file.clone();
                report.push(*diagnostic);
                self.unreadable.push(DependencyReport { shown, report });
                Target::Unreadable
            }
            Found::Library(source) => {
                // One shipped library, whoever asks: a project and `scpi` see the same `visa`, and so the same types.
                let shipped = (name.to_owned(), Origin::Shipped);
                let is_shipped = source.origin == Origin::Shipped;
                if is_shipped && let Some(target) = self.found.get(&shipped) {
                    return *target;
                }
                let shown = source.shown.clone();
                let mut budget = Budget { left: self.limits.max_library_size, over: false };
                let added = self.add(source, name.to_owned(), false, &mut budget);
                if budget.over
                    && let Some(library) = added.and_then(|index| self.loaded.get_mut(index))
                {
                    library.report.push(Diagnostic::new(Code::Lc0010, over_the_limit(self.limits), shown));
                }
                let target = added.map_or(Target::Missing, Target::Library);
                if is_shipped {
                    self.found.insert(shipped, target);
                }
                target
            }
        }
    }

    /// One diagnostic per cycle, on the first `use` of the first file that takes part in it (`docs/cli.md`, section 4.2).
    fn report_cycles(&mut self) {
        let edges: Vec<Vec<usize>> = self.loaded.iter().map(|library| library.uses.iter().map(|edge| edge.target).collect()).collect();
        for component in cycles(&edges) {
            self.report_cycle(&component);
        }
    }

    fn report_cycle(&mut self, component: &[usize]) {
        let members: HashSet<usize> = component.iter().copied().collect();
        let mut lines = Vec::new();
        let mut library_names = Vec::new();
        for index in component {
            let Some(library) = self.loaded.get(*index) else { continue };
            library_names.push(format!("`{}`", library.name));
            let Some(first) = library.uses.iter().find(|edge| members.contains(&edge.target)) else { continue };
            let Some(file) = library.files.get(first.file) else { continue };
            let span = file.model.as_ref().and_then(|model| model.source_map.span(first.id));
            lines.push((file.shown.clone(), span, *index));
        }
        lines.sort();
        library_names.sort();
        let names = library_names.join(", ");
        let mut lines = lines.into_iter();
        let Some((file, span, index)) = lines.next() else { return };
        let mut diagnostic = Diagnostic::new(Code::Lc2021, format!("libraries that use each other in a cycle: {names}"), file);
        diagnostic.span = span;
        diagnostic.related = lines.map(|(file, span, _)| Related { message: "this `use` is part of the cycle".to_owned(), file, span }).collect();
        match self.loaded.get_mut(index) {
            Some(library) if !library.checked => library.report.push(diagnostic),
            _ => self.report.push(diagnostic),
        }
    }
}

/// `LC0103` is about the extension, and `LC0104` about the declaration: a section belongs to a function (R-19).
fn judge_the_kind_of_file(shown: &str, model: &Model, checked: bool, sink: &mut Report) {
    let (file, map) = (&model.file, &model.source_map);
    let (is_type, id) = match &file.decl {
        Decl::Function(function) => (false, function.id),
        Decl::Extern(function) => (false, function.id),
        Decl::Type(ty) => (true, ty.id),
    };
    if is_type && shown.ends_with(".lcf") {
        let message = "a type goes in a `.lct` file, and a `.lcf` file holds a function";
        say(sink, checked, at(Code::Lc0103, message.to_owned(), shown, map, id));
    } else if !is_type && shown.ends_with(".lct") {
        let message = "a function goes in a `.lcf` file, and a `.lct` file holds a type";
        say(sink, checked, at(Code::Lc0103, message.to_owned(), shown, map, id));
    }
    if is_type {
        let sections = [
            file.panel.as_ref().map(|panel| ("panel", panel.id)),
            file.layout.as_ref().map(|layout| ("layout", layout.id)),
            file.terminals.as_ref().map(|terminals| ("terminals", terminals.id)),
            file.outline.as_ref().map(|outline| ("outline", outline.id)),
            file.icon.as_ref().map(|icon| ("icon", icon.id)),
        ];
        for (section, id) in sections.into_iter().flatten() {
            let message = format!("a `{section}` section belongs to a function, not to a type");
            say(sink, checked, at(Code::Lc0104, message, shown, map, id));
        }
    }
}

pub(crate) fn at(code: Code, message: String, shown: &str, map: &SourceMap, id: Id) -> Diagnostic {
    let mut diagnostic = Diagnostic::new(code, message, shown);
    diagnostic.span = map.span(id);
    diagnostic
}

/// A panic is a bug, reported on what it stopped while the rest goes on (`docs/architecture.md`, section 5). WASM traps
/// instead, and its host runs this work in a worker that it can restart.
pub(crate) fn last_resort<T>(work: impl FnOnce() -> T) -> Result<T, String> {
    panic::catch_unwind(AssertUnwindSafe(work)).map_err(|payload| panic_text(payload.as_ref()))
}

fn panic_text(payload: &(dyn Any + Send)) -> String {
    match (payload.downcast_ref::<&str>(), payload.downcast_ref::<String>()) {
        (Some(text), _) => (*text).to_owned(),
        (_, Some(text)) => text.clone(),
        _ => "a panic".to_owned(),
    }
}

/// The groups of nodes that reach each other, by Tarjan's algorithm, with a stack of its own: how long a chain of
/// libraries is depends on the program. A node alone counts only if it has an edge to itself.
pub(crate) fn cycles(edges: &[Vec<usize>]) -> Vec<Vec<usize>> {
    #[derive(Clone, Copy, Default)]
    struct State {
        order: Option<usize>,
        low: usize,
        waiting: bool,
    }
    let mut states = vec![State::default(); edges.len()];
    let mut waiting = Vec::new();
    let mut found = Vec::new();
    let mut count = 0;
    for start in 0..edges.len() {
        if states.get(start).is_none_or(|state| state.order.is_some()) {
            continue;
        }
        let mut frames = vec![(start, 0)];
        while let Some(&(node, next)) = frames.last() {
            if next == 0
                && let Some(state) = states.get_mut(node)
            {
                *state = State { order: Some(count), low: count, waiting: true };
                count += 1;
                waiting.push(node);
            }
            let child = edges.get(node).and_then(|children| children.get(next)).copied();
            if let Some(frame) = frames.last_mut() {
                frame.1 += 1;
            }
            if let Some(child) = child {
                let seen = states.get(child).copied().unwrap_or_default();
                match seen.order {
                    None => frames.push((child, 0)),
                    Some(order) if seen.waiting => {
                        if let Some(state) = states.get_mut(node) {
                            state.low = state.low.min(order);
                        }
                    }
                    Some(_) => {}
                }
                continue;
            }
            frames.pop();
            let state = states.get(node).copied().unwrap_or_default();
            if let Some(&(parent, _)) = frames.last()
                && let Some(parent) = states.get_mut(parent)
            {
                parent.low = parent.low.min(state.low);
            }
            if state.order == Some(state.low) {
                let mut component = Vec::new();
                while let Some(member) = waiting.pop() {
                    if let Some(state) = states.get_mut(member) {
                        state.waiting = false;
                    }
                    component.push(member);
                    if member == node {
                        break;
                    }
                }
                let on_itself = edges.get(node).is_some_and(|children| children.contains(&node));
                if component.len() > 1 || on_itself {
                    found.push(component);
                }
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use std::borrow::Cow;

    use super::*;
    use crate::check;

    const FUNCTION: &[u8] = b"labcraft 1\n\nfn f() -> () {}\n";

    /// A file of another name than `f` declares a function of its name (R-22), as `fn f` would in `f.lcf`.
    fn file(shown: &str, bytes: &[u8]) -> SourceFile {
        let stem = crate::file_name::stem(shown);
        let bytes = match std::str::from_utf8(bytes) {
            Ok(text) if stem != "f" && labcraft_format::is_name(&stem) => text.replace("fn f(", &format!("fn {stem}(")).into_bytes(),
            _ => bytes.to_vec(),
        };
        SourceFile { shown: shown.to_owned(), content: Content::Bytes(Cow::Owned(bytes)) }
    }

    fn library(name: &str, files: Vec<SourceFile>) -> LibrarySource {
        LibrarySource { files, ..LibrarySource::new(name.to_owned(), name.to_owned(), Origin::Project) }
    }

    fn uses(lines: &[&str]) -> Vec<u8> {
        let lines: String = lines.iter().map(|name| format!("use {name}\n")).collect();
        format!("labcraft 1\n\n{lines}\nfn f() -> () {{}}\n").into_bytes()
    }

    struct Nothing;

    impl Libraries for Nothing {
        fn find(&self, _: &str, _: Origin) -> Found {
            Found::NotFound
        }
    }

    /// A host that answers as a test says.
    struct Answering<F: Fn(&str, Origin) -> Found>(F);

    impl<F: Fn(&str, Origin) -> Found> Libraries for Answering<F> {
        fn find(&self, name: &str, by: Origin) -> Found {
            (self.0)(name, by)
        }
    }

    fn codes(root: LibrarySource, libraries: &dyn Libraries, limits: &Limits) -> Vec<&'static str> {
        let mut checked = check(root, libraries, &mut Interner::new(), limits);
        for dependency in checked.dependencies {
            checked.report.merge(dependency.report);
        }
        checked.report.finish();
        checked.report.diagnostics().iter().map(|diagnostic| diagnostic.code().as_str()).collect()
    }

    fn codes_of_files(files: Vec<SourceFile>) -> Vec<&'static str> {
        codes(library("", files), &Nothing, &Limits::default())
    }

    /// The diagnostics of the library given only, not of its dependencies, as (code, file, line).
    fn own_diagnostics(root: LibrarySource, libraries: &dyn Libraries) -> Vec<(&'static str, String, u32)> {
        let mut checked = check(root, libraries, &mut Interner::new(), &Limits::default());
        checked.report.finish();
        checked
            .report
            .diagnostics()
            .iter()
            .map(|diagnostic| (diagnostic.code().as_str(), diagnostic.file.clone(), diagnostic.span.map_or(0, |span| span.start.line)))
            .collect()
    }

    #[test]
    fn a_user_library_with_a_faulty_mask_gets_lc0107_on_the_lines_of_its_manifest() {
        // Lines: 1 `[mask]`, 2 `band` (fine), 3 `color`, 4 `nonsense`, 5 `band_place`.
        let mut root = library("", vec![file("f.lcf", FUNCTION)]);
        root.manifest = Some(Ok("[mask]\nband = \"A\"\ncolor = \"blue\"\nnonsense = 1\nband_place = \"left\"\n".to_owned()));
        let manifest = "labcraft.toml".to_owned();
        let expected = [("LC0107", manifest.clone(), 3), ("LC0107", manifest.clone(), 4), ("LC0107", manifest, 5)];
        assert_eq!(own_diagnostics(root, &Nothing), expected);
    }

    #[test]
    fn a_clean_mask_says_nothing() {
        let mut root = library("", vec![file("f.lcf", FUNCTION)]);
        root.manifest = Some(Ok("[mask]\nband = \"A\"\ncolor = \"#2F6F9F\"\nband_place = \"hidden\"\n".to_owned()));
        assert_eq!(own_diagnostics(root, &Nothing), []);
    }

    #[test]
    fn the_mask_warnings_of_a_dependency_are_not_said() {
        let root = || library("", vec![file("f.lcf", &uses(&["dep"]))]);
        let libraries = user_dependency("[mask]\ncolor = \"blue\"\nnonsense = 1\n");
        assert_eq!(own_diagnostics(root(), &libraries), []);
    }

    #[test]
    fn a_shipped_manifest_with_a_mask_table_is_read_without_lc0105() {
        assert_eq!(codes_of_manifest("name = \"dep\"\nversion = \"1\"\n\n[mask]\nband = \"D\"\ncolor = \"#2F6F9F\"\n"), Vec::<&str>::new());
    }

    #[test]
    fn a_clean_folder_is_counted() {
        let mut root = library("", vec![file("f.lcf", FUNCTION), file("T.lct", b"labcraft 1\n\ntype T = f64\n")]);
        root.sub_libraries.push(library("sub", vec![file("sub/g.lcf", FUNCTION)]));
        let checked = check(root, &Nothing, &mut Interner::new(), &Limits::default());
        assert_eq!(checked.report.errors() + checked.report.warnings(), 0);
        assert_eq!((checked.counts.libraries, checked.counts.functions, checked.counts.types), (2, 2, 1));
        assert_eq!(checked.files.len(), 3);
    }

    /// The files left out as blocks of primitives (spec A.1) come back by their name in reports, those of the
    /// sub-libraries too, not those of a dependency; a file named like one that is not its canonical form is a program.
    #[test]
    fn the_block_files_are_given_back() {
        let text = |name: &str| crate::primitive_blocks::FILES.iter().find(|&&(_, listed, _)| listed == name).map_or("", |&(_, _, text)| text);
        let mut root = library("", vec![file("add.lcf", text("add").as_bytes()), file("max.lcf", &uses(&["dep"]))]);
        root.sub_libraries.push(library("ops", vec![file("ops/pow.lcf", format!("\u{FEFF}{}", text("pow")).as_bytes())]));
        let dependency = Answering(|_: &str, _| {
            Found::Library(library("dep", vec![file("libs/dep/sub.lcf", text("sub").as_bytes()), file("libs/dep/g.lcf", FUNCTION)]))
        });
        let checked = check(root, &dependency, &mut Interner::new(), &Limits::default());
        assert!(checked.libraries.iter().any(|declared| declared.name == "dep"), "the dependency is read");
        assert_eq!(checked.block_files, ["add.lcf", "ops/pow.lcf"]);
        let files: Vec<&str> = checked.files.iter().map(|file| file.shown.as_str()).collect();
        assert_eq!(files, ["max.lcf"]);
    }

    #[test]
    fn a_folder_without_files_of_its_own_is_no_library() {
        let mut middle = library("a", Vec::new());
        middle.sub_libraries.push(library("b", vec![file("a/b/g.lcf", FUNCTION)]));
        let mut root = library("", vec![file("f.lcf", &uses(&["a.b"]))]);
        root.sub_libraries.push(middle);
        assert_eq!(codes(root, &Nothing, &Limits::default()), Vec::<&str>::new());
        let mut middle = library("a", Vec::new());
        middle.sub_libraries.push(library("b", vec![file("a/b/g.lcf", FUNCTION)]));
        let mut root = library("", vec![file("f.lcf", &uses(&["a"]))]);
        root.sub_libraries.push(middle);
        assert_eq!(codes(root, &Nothing, &Limits::default()), ["LC2004"]);
    }

    #[test]
    fn a_bad_file_hides_nothing_of_the_others() {
        let found = codes_of_files(vec![file("a.lcf", b"labcraft 1\n\nfn a( {\n"), file("b.lcf", &uses(&["nowhere"])), file("c.lcf", b"x")]);
        assert_eq!(found, ["LC1001", "LC2004", "LC0101"]);
    }

    #[test]
    fn a_file_in_the_wrong_kind_of_file_is_refused_and_still_known() {
        let ty = b"labcraft 1\n\ntype T = f64\n";
        let extern_ = b"labcraft 1\n\nextern rust(crate: \"a\", function: \"b\")\nfn g() -> (err: error)\n";
        let other = b"labcraft 1\n\ntype U = f64\n";
        let found = codes_of_files(vec![file("T.lcf", ty), file("f.lct", FUNCTION), file("g.lct", extern_), file("U.lct", other)]);
        assert_eq!(found, ["LC0103", "LC0103", "LC0103"]);
        let checked = check(library("", vec![file("T.lcf", ty), file("f.lct", FUNCTION)]), &Nothing, &mut Interner::new(), &Limits::default());
        assert_eq!((checked.counts.functions, checked.counts.types), (1, 1));
    }

    #[test]
    fn a_terminals_section_in_a_type_file_is_refused() {
        // R-19: a type file has no `terminals` section.
        let text = b"labcraft 1\n\ntype T = f64\n\nterminals {\n    top 5\n}\n";
        assert_eq!(codes_of_files(vec![file("T.lct", text)]), ["LC0104"]);
    }

    #[test]
    fn an_outline_section_in_a_type_file_is_refused() {
        // R-19: a type file has no `outline` section.
        let text = b"labcraft 1\n\ntype T = f64\n\noutline {\n    template d\n}\n";
        assert_eq!(codes_of_files(vec![file("T.lct", text)]), ["LC0104"]);
    }

    #[test]
    fn each_section_of_a_type_is_refused() {
        let text = b"labcraft 1\n\ntype T = f64\n\npanel {\n}\n\nlayout {\n}\n\nicon 32 {\n}\n";
        assert_eq!(codes_of_files(vec![file("T.lct", text)]), ["LC0104", "LC0104", "LC0104"]);
    }

    #[test]
    fn a_library_imported_twice_is_a_warning_and_a_related_place() {
        let root = library("", vec![file("f.lcf", &uses(&["time", "time"]))]);
        let mut checked = check(root, &Nothing, &mut Interner::new(), &Limits::default());
        checked.report.finish();
        let diagnostics = checked.report.diagnostics();
        assert_eq!(diagnostics.iter().map(|d| d.code().as_str()).collect::<Vec<_>>(), ["LC2020"]);
        assert_eq!(diagnostics[0].span.unwrap().start.line, 4);
        assert_eq!(diagnostics[0].related[0].span.unwrap().start.line, 3);
        assert_eq!(checked.report.status(false), labcraft_types::Status::Ok);
        assert_eq!(checked.report.status(true), labcraft_types::Status::Error);
    }

    #[test]
    fn the_primitives_are_found_and_cannot_be_replaced() {
        for name in ["core", "string", "array", "errors", "time", "ui"] {
            assert_eq!(codes_of_files(vec![file("f.lcf", &uses(&[name]))]), Vec::<&str>::new(), "{name}");
        }
        let asked = std::cell::Cell::new(false);
        let libraries = Answering(|_: &str, _| {
            asked.set(true);
            Found::NotFound
        });
        let mut root = library("", vec![file("f.lcf", &uses(&["string"]))]);
        root.sub_libraries.push(library("string", vec![file("string/g.lcf", b"not a program")]));
        assert_eq!(codes(root, &libraries, &Limits::default()), ["LC0101"]);
        assert!(!asked.get());
    }

    /// `bytes`, a primitive added after M0, ranks with the libraries shipped with LabCraft: a folder of the project or of a
    /// `--lib-path` replaces it, and a shipped library always sees the primitive (`docs/cli.md`, section 3; spec 14.1).
    #[test]
    fn a_primitive_added_after_m0_gives_way_to_a_folder_of_its_name() {
        let calls = |name: &str| {
            format!(
                "labcraft 1

use bytes

fn {name}() -> (n: i32) {{
    d = bytes.from_string(\"AB\")
    n = bytes.len(d)
}}
"
            )
        };
        // Alone, the primitive: its functions are found.
        assert_eq!(codes_of_files(vec![file("f.lcf", calls("f").as_bytes())]), Vec::<&str>::new());
        // A folder `bytes` of the project replaces it: it has no `from_string` and no `len`, so each call is unknown.
        let mut root = library("", vec![file("f.lcf", calls("f").as_bytes())]);
        root.sub_libraries.push(library("bytes", vec![file("bytes/g.lcf", FUNCTION)]));
        assert_eq!(codes(root, &Nothing, &Limits::default()), ["LC2002", "LC2002"], "it has neither `from_string` nor `len`");
        // So does a library of a `--lib-path`, which the host is asked for; `string` is never asked for.
        let asked = std::cell::RefCell::new(Vec::new());
        let libraries = Answering(|name: &str, by| {
            asked.borrow_mut().push((name.to_owned(), by));
            match name {
                "bytes" if by == Origin::Project => Found::Library(library(
                    "bytes",
                    vec![file(
                        "lib/bytes/len.lcf",
                        b"labcraft 1

fn len() -> (n: i32) {
    n = 2
}
",
                    )],
                )),
                _ => Found::NotFound,
            }
        });
        let root = library(
            "",
            vec![file(
                "f.lcf",
                b"labcraft 1

use bytes
use string

fn f() -> (n: i32) {
    n = bytes.len()
}
",
            )],
        );
        assert_eq!(codes(root, &libraries, &Limits::default()), Vec::<&str>::new(), "the `len` of the folder, with no input");
        assert_eq!(*asked.borrow(), [("bytes".to_owned(), Origin::Project)]);
    }

    #[test]
    fn a_sub_folder_comes_before_the_host_and_names_are_exact_and_normalized() {
        let refuse = Answering(|name: &str, _| panic!("asked for {name}"));
        let mut root = library("", vec![file("f.lcf", "labcraft 1\n\nuse caf\u{E9}\n\nfn f() -> () {}\n".as_bytes())]);
        root.sub_libraries.push(library("cafe\u{301}", vec![file("g.lcf", FUNCTION)]));
        assert_eq!(codes(root, &refuse, &Limits::default()), Vec::<&str>::new());
        let mut root = library("", vec![file("f.lcf", &uses(&["VISA"]))]);
        root.sub_libraries.push(library("visa", vec![file("visa/g.lcf", FUNCTION)]));
        assert_eq!(codes(root, &Nothing, &Limits::default()), ["LC2004"]);
    }

    #[test]
    fn folders_side_by_side_follow_the_rules_of_files() {
        let mut root = library("", vec![file("f.lcf", FUNCTION)]);
        root.sub_libraries.push(library("Visa", vec![file("Visa/g.lcf", FUNCTION)]));
        root.sub_libraries.push(library("visa", vec![file("visa/g.lcf", FUNCTION)]));
        root.sub_libraries.push(library("nul", vec![file("nul/g.lcf", FUNCTION)]));
        root.sub_libraries.push(library("caf\u{E9}", vec![file("caf\u{E9}/g.lcf", FUNCTION)]));
        root.sub_libraries.push(library("cafe\u{301}", vec![file("cafe\u{301}/g.lcf", FUNCTION)]));
        let mut checked = check(root, &Nothing, &mut Interner::new(), &Limits::default());
        checked.report.finish();
        let found: Vec<(&str, &str)> =
            checked.report.diagnostics().iter().map(|diagnostic| (diagnostic.code().as_str(), diagnostic.file.as_str())).collect();
        assert_eq!(found, [("LC2024", "caf\u{E9}"), ("LC2025", "nul"), ("LC2024", "visa")], "once for each pair, on the last one");
        assert!(checked.report.diagnostics().iter().all(|diagnostic| !diagnostic.message.contains("  ")));
        let mut inner = library("a", vec![file("a/f.lcf", FUNCTION)]);
        inner.sub_libraries.push(library("Aux", vec![file("a/Aux/g.lcf", FUNCTION)]));
        let mut root = library("", vec![file("f.lcf", FUNCTION)]);
        root.sub_libraries.push(inner);
        assert_eq!(codes(root, &Nothing, &Limits::default()), ["LC2025"], "at any depth");
    }

    #[test]
    fn a_folder_with_a_dot_in_its_name_is_not_a_path() {
        let mut root = library("", vec![file("f.lcf", &uses(&["a.b"]))]);
        root.sub_libraries.push(library("a.b", vec![file("a.b/g.lcf", FUNCTION)]));
        assert_eq!(codes(root, &Nothing, &Limits::default()), ["LC2004"]);
    }

    #[test]
    fn nothing_can_use_the_folder_given() {
        let root = library("project", vec![file("f.lcf", &uses(&["project"]))]);
        assert_eq!(codes(root, &Nothing, &Limits::default()), ["LC2004"]);
    }

    fn shipped(name: &str, files: Vec<SourceFile>) -> LibrarySource {
        LibrarySource { origin: Origin::Shipped, shown: format!("<labcraft>/{name}"), ..library(name, files) }
    }

    /// #431: a shipped file already read is taken as it is by a check whose interner is a copy of the one that read it.
    /// Its bytes here do not parse, so a check that read them again would say so.
    #[test]
    fn a_shipped_file_already_read_is_not_read_again() {
        const READ: &[u8] = b"labcraft 1\n\nfn o() -> () {}\n";
        let mut names = Interner::new();
        let read = read(READ, &mut names, &Limits::default());
        let names = names.freeze();
        let already = Arc::new(ReadFile { bytes: b"not a program", read: Some(read), names: names.id() });
        let codes_with = |content: Content, origin: Origin, mut interner: Interner| {
            let libraries = Answering(|name: &str, _| match name {
                "visa" => Found::Library(LibrarySource {
                    origin,
                    ..shipped("visa", vec![SourceFile { shown: "<labcraft>/visa/o.lcf".to_owned(), content: copy(&content) }])
                }),
                _ => Found::NotFound,
            });
            let root = library("", vec![file("f.lcf", &uses(&["visa"]))]);
            let mut checked = check(root, &libraries, &mut interner, &Limits::default());
            for dependency in checked.dependencies {
                checked.report.merge(dependency.report);
            }
            checked.report.finish();
            checked.report.diagnostics().iter().map(|diagnostic| diagnostic.code().as_str()).collect::<Vec<_>>()
        };
        let as_read = codes_with(Content::Bytes(Cow::Borrowed(READ)), Origin::Shipped, Interner::new());
        let taken = codes_with(Content::Read(Arc::clone(&already)), Origin::Shipped, names.copy());
        assert_eq!(taken, as_read);
        let read_again = codes_with(Content::Read(Arc::clone(&already)), Origin::Shipped, Interner::new());
        assert_ne!(read_again, as_read, "another interner reads the bytes");
        let not_shipped = codes_with(Content::Read(already), Origin::Project, names.copy());
        assert_ne!(not_shipped, as_read, "a file that is not shipped is read from its bytes");
    }

    /// `visa` is in a project and shipped, and the shipped `scpi` uses `visa`: the rule of `docs/cli.md`, section 3.
    #[test]
    fn a_shipped_library_sees_only_what_is_shipped() {
        let asked = std::cell::RefCell::new(Vec::new());
        let libraries = Answering(|name: &str, by| {
            asked.borrow_mut().push((name.to_owned(), by));
            match name {
                "scpi" => Found::Library(shipped("scpi", vec![file("<labcraft>/scpi/q.lcf", &uses(&["visa"]))])),
                "visa" => Found::Library(shipped("visa", vec![file("<labcraft>/visa/o.lcf", FUNCTION)])),
                _ => Found::NotFound,
            }
        });
        let mut root = library("", vec![file("f.lcf", &uses(&["scpi", "visa"]))]);
        root.sub_libraries.push(library("visa", vec![file("visa/g.lcf", FUNCTION)]));
        let checked = check(root, &libraries, &mut Interner::new(), &Limits::default());
        assert_eq!(checked.report.errors() + checked.report.warnings(), 0);
        assert_eq!(*asked.borrow(), [("scpi".to_owned(), Origin::Project), ("visa".to_owned(), Origin::Shipped)]);
        assert_eq!(checked.counts.libraries, 2, "dependencies are not counted");
        assert_eq!(checked.files.len(), 2, "dependencies are not among the files checked");
    }

    #[test]
    fn a_project_and_a_shipped_library_share_the_shipped_library_they_both_use() {
        let calls = std::cell::Cell::new(0);
        let libraries = Answering(|name: &str, _| {
            calls.set(calls.get() + 1);
            match name {
                "scpi" => Found::Library(shipped("scpi", vec![file("<labcraft>/scpi/q.lcf", &uses(&["visa"]))])),
                "visa" => Found::Library(shipped("visa", vec![file("<labcraft>/visa/o.lcf", FUNCTION)])),
                _ => Found::NotFound,
            }
        });
        let loaded = |lines: &[&str]| {
            let root = library("", vec![file("f.lcf", &uses(lines))]);
            load(root, &libraries, &mut Interner::new(), &Limits::default(), &mut Report::new(10)).0.len()
        };
        assert_eq!(loaded(&["scpi", "visa"]), 3);
        assert_eq!(loaded(&["visa", "scpi"]), 3);
        assert!(calls.get() >= 4);
    }

    #[test]
    fn a_dependency_gives_its_errors_and_keeps_its_warnings() {
        let libraries = Answering(|name: &str, _| match name {
            "warned" => Found::Library(library("warned", vec![file("warned/a.lcf", &uses(&["time", "time"]))])),
            "broken" => Found::Library(library("broken", vec![file("broken/a.lcf", b"labcraft 1\n\nfn a( {\n")])),
            "lost" => Found::Library(library("lost", vec![file("lost/a.lcf", &uses(&["nowhere"]))])),
            "locked" => Found::Unreadable(Box::new(Diagnostic::new(Code::Lc0001, "cannot read", "locked"))),
            _ => Found::NotFound,
        });
        let root = library("", vec![file("f.lcf", &uses(&["broken", "locked", "lost", "warned"]))]);
        assert_eq!(codes(root, &libraries, &Limits::default()), ["LC1001", "LC0001", "LC2004"]);
    }

    #[test]
    fn a_dependency_with_a_body_that_does_not_parse_is_the_cause_and_is_located() {
        let libraries = Answering(|_: &str, _| Found::Library(library("dep", vec![file("dep/a.lcf", b"labcraft 1\n\nfn a( {\n")])));
        let checked = check(library("", vec![file("f.lcf", &uses(&["dep"]))]), &libraries, &mut Interner::new(), &Limits::default());
        assert_eq!(checked.report.errors(), 0, "it is said apart, since several folders can read it");
        assert_eq!(checked.dependencies.len(), 1);
        assert_eq!(checked.dependencies[0].shown, "dep");
        assert_eq!(checked.dependencies[0].report.errors(), 1);
        assert_eq!(checked.dependencies[0].report.diagnostics()[0].file, "dep/a.lcf");
    }

    #[test]
    fn libraries_that_use_each_other_give_one_diagnostic_with_the_others_related() {
        let mut root = library("", vec![file("f.lcf", &uses(&["a"]))]);
        root.sub_libraries.push(library("a", vec![file("a/x.lcf", &uses(&["b"]))]));
        root.sub_libraries.push(library("b", vec![file("b/x.lcf", &uses(&["c"]))]));
        root.sub_libraries.push(library("c", vec![file("c/x.lcf", &uses(&["a"]))]));
        let mut checked = check(root, &Nothing, &mut Interner::new(), &Limits::default());
        checked.report.finish();
        let diagnostics = checked.report.diagnostics();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!((diagnostics[0].code(), diagnostics[0].file.as_str()), (Code::Lc2021, "a/x.lcf"));
        assert_eq!(diagnostics[0].span.unwrap().start.line, 3);
        let related: Vec<&str> = diagnostics[0].related.iter().map(|related| related.file.as_str()).collect();
        assert_eq!(related, ["b/x.lcf", "c/x.lcf"]);
        assert!(diagnostics[0].message.contains("`a`, `b`, `c`"), "{}", diagnostics[0].message);
    }

    #[test]
    fn a_library_that_uses_itself_is_a_cycle_and_so_is_one_through_a_dependency() {
        let mut root = library("", Vec::new());
        root.sub_libraries.push(library("a", vec![file("a/x.lcf", &uses(&["a"]))]));
        assert_eq!(codes(root, &Nothing, &Limits::default()), ["LC2021"]);
        let libraries = Answering(|name: &str, _| match name {
            "d" => Found::Library(library("d", vec![file("d/x.lcf", &uses(&["e"]))])),
            "e" => Found::Library(library("e", vec![file("e/x.lcf", &uses(&["d"]))])),
            _ => Found::NotFound,
        });
        assert_eq!(codes(library("", vec![file("f.lcf", &uses(&["d"]))]), &libraries, &Limits::default()), ["LC2021"]);
    }

    #[test]
    fn no_chain_of_libraries_takes_the_stack() {
        let libraries = Answering(|name: &str, _| {
            let number: u32 = name.strip_prefix('l').unwrap().parse().unwrap();
            if number == 100_000 {
                return Found::NotFound;
            }
            let next = format!("l{}", number + 1);
            Found::Library(library(name, vec![file("x.lcf", &uses(&[&next]))]))
        });
        // On the default stack of a test thread, far below what a recursion over 100,000 libraries takes.
        assert_eq!(codes(library("", vec![file("f.lcf", &uses(&["l0"]))]), &libraries, &Limits::default()), ["LC2004"]);
    }

    #[test]
    fn what_has_no_cycle_has_no_report() {
        assert_eq!(cycles(&[vec![1, 2], vec![2], vec![]]), Vec::<Vec<usize>>::new());
        assert_eq!(cycles(&[]), Vec::<Vec<usize>>::new());
        let mut two = cycles(&[vec![1], vec![0], vec![3], vec![2], vec![0, 5], vec![5], vec![5]]);
        two.iter_mut().for_each(|component| component.sort_unstable());
        two.sort();
        assert_eq!(two, [vec![0, 1], vec![2, 3], vec![5]]);
    }

    #[test]
    fn a_host_error_stays_with_the_file_it_could_not_read() {
        let mut root = library("", vec![SourceFile { shown: "locked.lcf".to_owned(), content: Content::Unread }, file("f.lcf", FUNCTION)]);
        root.report.push(Diagnostic::new(Code::Lc0001, "cannot read", "locked.lcf"));
        let checked = check(root, &Nothing, &mut Interner::new(), &Limits::default());
        assert_eq!(checked.report.errors(), 1);
        assert_eq!((checked.counts.libraries, checked.counts.functions), (1, 1));
    }

    #[test]
    fn a_library_over_its_limit_keeps_what_comes_first() {
        let mut limits = Limits::default();
        limits.max_library_size = FUNCTION.len() as u64 + 1;
        let mut root = library("", vec![file("a.lcf", FUNCTION), file("b.lcf", b"not a program"), file("c.lcf", b"")]);
        root.sub_libraries.push(library("sub", vec![file("sub/g.lcf", FUNCTION)]));
        let checked = check(root, &Nothing, &mut Interner::new(), &limits);
        assert_eq!(checked.report.errors(), 1);
        assert_eq!(checked.report.diagnostics()[0].code(), Code::Lc0010);
        assert_eq!(checked.files.iter().map(|file| file.shown.as_str()).collect::<Vec<_>>(), ["a.lcf"]);
    }

    fn shipped_with_manifest(text: &str, files: Vec<SourceFile>) -> LibrarySource {
        LibrarySource { manifest: Some(Ok(text.to_owned())), ..shipped("dep", files) }
    }

    fn codes_of_manifest(text: &str) -> Vec<&'static str> {
        let extern_ = b"labcraft 1\n\nextern rust(crate: \"a\", function: \"b\")\nfn close() -> (err: error)\n";
        let text = text.to_owned();
        let libraries = Answering(move |_: &str, _| {
            Found::Library(shipped_with_manifest(&text, vec![file("<labcraft>/dep/close.lcf", extern_), file("<labcraft>/dep/open.lcf", FUNCTION)]))
        });
        codes(library("", vec![file("f.lcf", &uses(&["dep"]))]), &libraries, &Limits::default())
    }

    #[test]
    fn resources_names_an_opaque_type_of_the_library() {
        let codes_with = |resources: &str| {
            let text = format!("name = \"dep\"\nversion = \"1\"\nresources = [{resources}]\n");
            let libraries = Answering(move |_: &str, _| {
                let files = vec![
                    file("<labcraft>/dep/open.lcf", FUNCTION),
                    file("<labcraft>/dep/link.lct", b"labcraft 1\n\ntype link = opaque\n"),
                    file("<labcraft>/dep/other.lct", b"labcraft 1\n\ntype other = struct { x: f64 }\n"),
                ];
                Found::Library(shipped_with_manifest(&text, files))
            });
            codes(library("", vec![file("f.lcf", &uses(&["dep"]))]), &libraries, &Limits::default())
        };
        assert_eq!(codes_with("\"link\""), Vec::<&str>::new());
        assert_eq!(codes_with("\"lnik\""), ["LC0105"], "a typo would silence the warnings of 8.1");
        assert_eq!(codes_with("\"other\""), ["LC0105"], "a struct is not opaque");
    }

    #[test]
    fn a_manifest_is_read_whole_for_a_shipped_library() {
        assert_eq!(codes_of_manifest("name = \"dep\"\nversion = \"1\"\nalways = [\"close\"]\n"), Vec::<&str>::new());
        assert_eq!(codes_of_manifest("name = \"dep\""), ["LC0105"]);
        assert_eq!(codes_of_manifest("name = \"other\"\nversion = \"1\"\n"), ["LC0105"]);
        assert_eq!(codes_of_manifest("name = \"dep\"\nversion = \"1\"\nalways = [\"open\"]\n"), ["LC0105"]);
        assert_eq!(codes_of_manifest("name = \"dep\"\nversion = \"1\"\nalways = [\"nowhere\"]\n"), ["LC0105"]);
        assert_eq!(codes_of_manifest("name = \"dep\"\nversion = \"1\"\nnonsense = 1\n"), ["LC0105"]);
    }

    const CLOSE: &[u8] = b"labcraft 1\n\nextern rust(crate: \"a\", function: \"b\")\nfn close() -> (err: error)\n";

    /// A library of the user found by `--lib-path` (rule 3 of `docs/cli.md`, section 3), with this manifest.
    fn user_dependency(manifest: &str) -> impl Libraries {
        let text = manifest.to_owned();
        Answering(move |_: &str, _| {
            let files = vec![file("libs/dep/close.lcf", CLOSE), file("libs/dep/open.lcf", FUNCTION)];
            Found::Library(LibrarySource { manifest: Some(Ok(text.clone())), ..library("dep", files) })
        })
    }

    fn always_of_dep(libraries: &dyn Libraries) -> usize {
        let checked = check(library("", vec![file("f.lcf", &uses(&["dep"]))]), libraries, &mut Interner::new(), &Limits::default());
        checked.libraries.iter().find(|declared| declared.name == "dep").map_or(0, |declared| declared.always.len())
    }

    /// #138: `always` holds whichever rule found the library.
    #[test]
    fn a_user_library_gives_its_always_and_its_resources_and_nothing_else() {
        let root = || library("", vec![file("f.lcf", &uses(&["dep"]))]);
        let codes_with = |manifest: &str| codes(root(), &user_dependency(manifest), &Limits::default());
        assert_eq!(always_of_dep(&user_dependency("name = \"dep\"\nalways = [\"close\"]\n")), 1);
        assert_eq!(always_of_dep(&user_dependency("always = [\"close\"]\nversion = 3\nnonsense = 1\n[mask]\nband = \"D\"\n")), 1);
        assert_eq!(codes_with("always = [\"close\"]\nversion = 3\nnonsense = 1\n"), Vec::<&str>::new(), "its other keys are ignored");
        assert_eq!(codes_with("[mask]\nband = \"D\"\n"), Vec::<&str>::new(), "a mask alone has no name");
        assert_eq!(codes_with("name = \"other\"\n"), ["LC0105"]);
        assert_eq!(codes_with("name = 1\n"), ["LC0105"]);
        assert_eq!(codes_with("always = [\"open\"]\n"), ["LC0105"], "open is no native function");
        assert_eq!(codes_with("always = \"close\"\n"), ["LC0105"]);
        assert_eq!(codes_with("resources = [\"session\"]\n"), ["LC0105"], "it has no opaque type");
        // A manifest lost in a library with a native function is an error, a dependency's too (owner, 2026-11-19).
        assert_eq!(codes_with("nonsense"), ["LC0105"]);
        assert_eq!(always_of_dep(&user_dependency("nonsense")), 0);
    }

    /// Why the host could not read a manifest: `LC0105` in a library that has a native function, `LC0106` otherwise, kept for
    /// when a dependency is itself checked.
    #[test]
    fn a_manifest_the_host_could_not_read_is_an_error_only_where_always_can_mark() {
        let dependency = |files: Vec<SourceFile>| {
            Answering(move |_: &str, _| {
                let files = files.iter().map(|file| SourceFile { shown: file.shown.clone(), content: copy(&file.content) }).collect();
                Found::Library(LibrarySource { manifest: Some(Err("it is not UTF-8".into())), ..library("dep", files) })
            })
        };
        let root = || library("", vec![file("f.lcf", &uses(&["dep"]))]);
        let native = dependency(vec![file("libs/dep/close.lcf", CLOSE)]);
        assert_eq!(codes(root(), &native, &Limits::default()), ["LC0105"]);
        let plain = dependency(vec![file("libs/dep/open.lcf", FUNCTION)]);
        assert_eq!(codes(root(), &plain, &Limits::default()), Vec::<&str>::new());
        let mut checked = library("", vec![file("f.lcf", FUNCTION)]);
        checked.manifest = Some(Err("it is not UTF-8".into()));
        assert_eq!(codes(checked, &Nothing, &Limits::default()), ["LC0106"]);
    }

    const LINK: &[u8] = b"labcraft 1\n\ntype link = opaque\n";
    const HOLD: &[u8] = b"labcraft 1\n\nfn hold(l: [link]) -> (l: [link]) {\n    l = l\n}\n";

    /// A library of the user found by `--lib-path`, with a native function, an opaque type, a function written in LabCraft
    /// that receives an array of it, and this manifest.
    fn atomic_dependency(manifest: &str) -> impl Libraries {
        let manifest = manifest.to_owned();
        Answering(move |_: &str, _| {
            let files = vec![
                file("libs/dep/close.lcf", CLOSE),
                file("libs/dep/open.lcf", FUNCTION),
                file("libs/dep/link.lct", LINK),
                file("libs/dep/hold.lcf", HOLD),
            ];
            Found::Library(LibrarySource { manifest: Some(Ok(manifest.clone())), ..library("dep", files) })
        })
    }

    /// `atomic` marks a function of its library written in LabCraft that receives a resource (spec 8.1, 0.5.0).
    #[test]
    fn atomic_marks_a_function_written_in_labcraft_that_receives_a_resource() {
        let root = || library("", vec![file("f.lcf", &uses(&["dep"]))]);
        let codes_with = |manifest: &str| codes(root(), &atomic_dependency(manifest), &Limits::default());
        assert_eq!(codes_with("resources = [\"link\"]\natomic = [\"hold\"]\n"), Vec::<&str>::new(), "an array of a resource holds it");
        assert_eq!(codes_with("resources = [\"link\"]\natomic = \"hold\"\n"), ["LC0105"], "not a list");
        assert_eq!(codes_with("resources = [\"link\"]\natomic = [\"nowhere\"]\n"), ["LC0105"], "no function of it");
        assert_eq!(codes_with("resources = [\"link\"]\natomic = [\"close\"]\n"), ["LC0105"], "a native function");
        assert_eq!(codes_with("resources = [\"link\"]\natomic = [\"open\"]\n"), ["LC0105"], "it receives no resource");
        assert_eq!(codes_with("atomic = [\"hold\"]\n"), ["LC0105"], "`link` is no resource without `resources`");
        let checked = check(root(), &atomic_dependency("resources = [\"link\"]\natomic = [\"hold\"]\n"), &mut Interner::new(), &Limits::default());
        let dep = checked.libraries.iter().find(|declared| declared.name == "dep").map(|declared| declared.atomic.len());
        assert_eq!(dep, Some(1));
    }

    /// Q3 of #374 (owner, 2026-11-29): a manifest lost in a library that has a function written in LabCraft that receives a
    /// resource is an error, as in a library with a native function; a dependency's too.
    #[test]
    fn a_manifest_lost_where_atomic_can_mark_is_an_error() {
        let with_a_resource = |root_files: Vec<SourceFile>| {
            let mut root = library("", root_files);
            let mut sub = library("dep", vec![file("dep/link.lct", LINK), file("dep/hold.lcf", HOLD)]);
            sub.manifest = Some(Ok("resources = [\"link\"\n".to_owned()));
            root.sub_libraries.push(sub);
            codes(root, &Nothing, &Limits::default())
        };
        // Its own `link` is no resource once its manifest is lost: what it receives is a resource of another library.
        assert_eq!(with_a_resource(vec![file("f.lcf", FUNCTION)]), ["LC0106"]);
        let mut root = library("", vec![file("f.lcf", &uses(&["dep"]))]);
        root.manifest = Some(Err("it is not UTF-8".into()));
        assert_eq!(codes(root, &atomic_dependency("resources = [\"link\"]\n"), &Limits::default()), ["LC0106"]);
        let mut sub = library("own", vec![file("own/keep.lcf", b"labcraft 1\n\nuse dep\n\nfn keep(l: dep.link) -> (l: dep.link) {\n    l = l\n}\n")]);
        sub.manifest = Some(Err("it is not UTF-8".into()));
        let mut root = library("", vec![file("f.lcf", FUNCTION)]);
        root.sub_libraries.push(sub);
        assert_eq!(codes(root, &atomic_dependency("resources = [\"link\"]\n"), &Limits::default()), ["LC0105"]);
    }

    /// A library with a file that does not read keeps what its manifest says of `atomic`: a name that file may declare is not
    /// judged, the others are, and a lost manifest is judged on the functions that read (Q3).
    #[test]
    fn a_file_that_does_not_read_keeps_the_judgment_of_atomic() {
        let lost_in = |files: Vec<SourceFile>| {
            let mut sub = library("own", files);
            sub.manifest = Some(Err("it is not UTF-8".into()));
            let mut root = library("", vec![file("f.lcf", FUNCTION)]);
            root.sub_libraries.push(sub);
            let mut codes = codes(root, &atomic_dependency("resources = [\"link\"]\n"), &Limits::default());
            codes.retain(|code| code.starts_with("LC01"));
            codes
        };
        let keep = file("own/keep.lcf", b"labcraft 1\n\nuse dep\n\nfn keep(l: dep.link) -> (l: dep.link) {\n    l = l\n}\n");
        let bad = || file("own/bad.lcf", b"labcraft 1\n\nfn bad(");
        assert_eq!(lost_in(vec![keep, bad()]), ["LC0105"], "`keep` receives a resource");
        assert_eq!(lost_in(vec![file("own/g.lcf", FUNCTION), bad()]), ["LC0106"], "no function that reads receives one");
        let codes_with = |manifest: &str| {
            let mut root = library("", vec![file("f.lcf", FUNCTION)]);
            let files = vec![
                file("dep/close.lcf", CLOSE),
                file("dep/link.lct", LINK),
                file("dep/hold.lcf", HOLD),
                file("dep/bad.lcf", b"labcraft 1\n\nfn bad("),
            ];
            let mut sub = library("dep", files);
            sub.manifest = Some(Ok(manifest.to_owned()));
            root.sub_libraries.push(sub);
            let mut codes = codes(root, &Nothing, &Limits::default());
            codes.retain(|code| code.starts_with("LC01"));
            codes
        };
        assert_eq!(codes_with("resources = [\"link\"]\natomic = [\"close\", \"bad\"]\n"), ["LC0105"], "`close` is native; `bad` may be in bad.lcf");
    }

    fn copy(content: &Content) -> Content {
        match content {
            Content::Bytes(bytes) => Content::Bytes(bytes.clone()),
            Content::Read(file) => Content::Read(Arc::clone(file)),
            Content::Unread => Content::Unread,
        }
    }

    #[test]
    fn the_manifest_of_a_folder_checked_says_its_warning_and_the_folder_given_has_no_name_to_check() {
        let mut root = library("", vec![file("f.lcf", FUNCTION)]);
        root.manifest = Some(Ok("nonsense".to_owned()));
        assert_eq!(codes(root, &Nothing, &Limits::default()), ["LC0106"]);
        let mut root = library("", vec![file("f.lcf", FUNCTION)]);
        root.manifest = Some(Ok("name = \"anything\"\n".to_owned()));
        assert_eq!(codes(root, &Nothing, &Limits::default()), Vec::<&str>::new());
        let mut root = library("", vec![file("f.lcf", FUNCTION)]);
        let mut sub = library("dep", vec![file("dep/close.lcf", CLOSE)]);
        sub.manifest = Some(Ok("name = \"dep\"\nalways = [\"close\"]\n".to_owned()));
        root.sub_libraries.push(sub);
        assert_eq!(codes(root, &Nothing, &Limits::default()), Vec::<&str>::new());
    }

    /// One folder is `libs.dep` from the folder given and `dep` from a `--lib-path`: its manifest names the folder itself.
    #[test]
    fn the_name_of_a_manifest_is_that_of_its_folder_however_deep() {
        // A folder with a `.` in its name is no library that a `use` can name, and still has a manifest of its own.
        let mut root = library("", vec![file("f.lcf", FUNCTION)]);
        let mut dotted = library("a.b", vec![file("a.b/close.lcf", CLOSE)]);
        dotted.manifest = Some(Ok("name = \"a.b\"\nalways = [\"close\"]\n".to_owned()));
        root.sub_libraries.push(dotted);
        assert_eq!(codes(root, &Nothing, &Limits::default()), Vec::<&str>::new());
        let nested = |manifest: &str| {
            let mut root = library("", vec![file("f.lcf", FUNCTION)]);
            let mut libs = library("libs", Vec::new());
            let mut dep = library("dep", vec![file("libs/dep/close.lcf", CLOSE)]);
            dep.manifest = Some(Ok(manifest.to_owned()));
            libs.sub_libraries.push(dep);
            root.sub_libraries.push(libs);
            codes(root, &Nothing, &Limits::default())
        };
        assert_eq!(nested("name = \"dep\"\nalways = [\"close\"]\n"), Vec::<&str>::new());
        assert_eq!(nested("name = \"libs.dep\"\n"), ["LC0105"]);
        let libraries = Answering(|_: &str, _| {
            let source = library("tools.dep", vec![file("libs/tools/dep/close.lcf", CLOSE)]);
            Found::Library(LibrarySource { manifest: Some(Ok("name = \"dep\"\nalways = [\"close\"]\n".to_owned())), ..source })
        });
        assert_eq!(codes(library("", vec![file("f.lcf", &uses(&["tools.dep"]))]), &libraries, &Limits::default()), Vec::<&str>::new());
    }

    /// A list cut to nothing still counts: the status of a run comes from the counts.
    #[test]
    fn a_report_cut_to_nothing_still_counts_the_errors_of_a_dependency() {
        let libraries = Answering(|_: &str, _| Found::Library(library("dep", vec![file("dep/a.lcf", b"labcraft 1\n\nfn a( {\n")])));
        let mut limits = Limits::default();
        limits.max_report = 0;
        let checked = check(library("", vec![file("f.lcf", &uses(&["dep"]))]), &libraries, &mut Interner::new(), &limits);
        assert_eq!(checked.dependencies[0].report.errors(), 1);
    }

    #[test]
    fn a_dependency_sees_the_primitives_the_host_and_nothing_of_the_folder_given() {
        let libraries = Answering(|name: &str, _| match name {
            "dep" => Found::Library(library("dep", vec![file("dep/a.lcf", &uses(&["here"]))])),
            _ => Found::NotFound,
        });
        let mut root = library("", vec![file("f.lcf", &uses(&["dep"]))]);
        root.sub_libraries.push(library("here", vec![file("here/a.lcf", FUNCTION)]));
        assert_eq!(codes(root, &libraries, &Limits::default()), ["LC2004"]);
    }

    #[test]
    fn what_is_checked_elsewhere_is_read_and_says_only_a_cycle_here() {
        let libraries = Answering(|_: &str, _| {
            let mut source = library("dep", vec![file("dep/a.lcf", b"labcraft 1\n\nfn a( {\n")]);
            source.checked_elsewhere = true;
            Found::Library(source)
        });
        let checked = check(library("", vec![file("f.lcf", &uses(&["dep"]))]), &libraries, &mut Interner::new(), &Limits::default());
        assert_eq!(checked.report.errors(), 0);
        assert!(checked.dependencies.is_empty());
        let libraries = Answering(|_: &str, _| {
            let mut source = library("dep", vec![file("dep/a.lcf", &uses(&["dep", "nowhere"]))]);
            source.checked_elsewhere = true;
            Found::Library(source)
        });
        assert_eq!(codes(library("", vec![file("f.lcf", &uses(&["dep"]))]), &libraries, &Limits::default()), ["LC2021"]);
    }

    #[test]
    fn the_limits_of_the_user_do_not_apply_to_what_is_embedded() {
        let text = "name = \"dep\"\nversion = \"1\"\nalways = [\"close\"]\n".to_owned();
        let extern_ = b"labcraft 1\n\nextern rust(crate: \"a\", function: \"b\")\nfn close() -> (err: error)\n";
        let libraries = Answering(move |_: &str, _| Found::Library(shipped_with_manifest(&text, vec![file("<labcraft>/dep/close.lcf", extern_)])));
        let mut limits = Limits::default();
        limits.max_file_size = 60;
        let text = uses(&["dep"]);
        assert!(text.len() < 60);
        assert_eq!(codes(library("", vec![file("f.lcf", &text)]), &libraries, &limits), Vec::<&str>::new());
    }

    #[test]
    fn a_function_that_did_not_read_may_be_the_one_marked_always() {
        let text = "name = \"dep\"\nversion = \"1\"\nalways = [\"close\"]\n".to_owned();
        let libraries = Answering(move |_: &str, _| {
            Found::Library(shipped_with_manifest(&text, vec![file("<labcraft>/dep/close.lcf", b"labcraft 1\n\nfn a( {\n")]))
        });
        assert_eq!(codes(library("", vec![file("f.lcf", &uses(&["dep"]))]), &libraries, &Limits::default()), ["LC1001"]);
    }

    #[test]
    fn a_panic_is_an_internal_error_with_its_cause() {
        let previous = panic::take_hook();
        panic::set_hook(Box::new(|_| {}));
        let text: Result<(), String> = last_resort(|| panic!("a bug"));
        let formatted: Result<(), String> = last_resort(|| panic!("a bug of {}", "f"));
        let other: Result<(), String> = last_resort(|| panic::panic_any(1));
        panic::set_hook(previous);
        assert_eq!(text.unwrap_err(), "a bug");
        assert_eq!(formatted.unwrap_err(), "a bug of f");
        assert_eq!(other.unwrap_err(), "a panic");
    }

    /// A sub-library `meter` of the folder given, whose `link` is a resource, with these functions, each in its file, and
    /// `atomic` marking those named: the diagnostics `LC4010` of a check of the folder, and of a check for a run.
    fn waits_of(atomic: &[&str], functions: &[(&str, &str)]) -> Vec<Diagnostic> {
        let mut files = vec![file("meter/link.lct", LINK)];
        files.extend(
            functions
                .iter()
                .map(|(name, text)| file(&format!("meter/{name}.lcf"), format!("labcraft 1\n\nuse notifier\nuse queue\n\n{text}").as_bytes())),
        );
        let mut sub = library("meter", files);
        let marked: Vec<String> = atomic.iter().map(|name| format!("\"{name}\"")).collect();
        sub.manifest = Some(Ok(format!("resources = [\"link\"]\natomic = [{}]\n", marked.join(", "))));
        let mut root = library("", vec![file("f.lcf", FUNCTION)]);
        root.sub_libraries.push(sub);
        let mut checked = check(root, &Nothing, &mut Interner::new(), &Limits::default());
        checked.report.finish();
        checked.report.diagnostics().iter().filter(|diagnostic| diagnostic.code() == Code::Lc4010).cloned().collect()
    }

    /// An `atomic` function of `meter` that calls `callee` with its queue.
    fn holding(name: &str, callee: &str) -> String {
        format!("fn {name}(l: link, q: queue<f64>) -> (l: link, err: error) {{\n    e1 = {callee}(q)\n    l = l\n    err = e1\n}}\n")
    }

    /// A function that waits on its queue twice, whatever the timeout.
    const PULL: &str = "fn pull(q: queue<f64>) -> (err: error) {\n    v, e1 = queue.dequeue(q, timeout: 1 s)\n    e2 = queue.enqueue(q, v, err: e1)\n    err = e2\n}\n";

    /// Spec 8.1 (0.7.0): an `atomic` function waits for no other loop, in its body or in a function it calls, at any depth,
    /// whatever its timeout (`LC4010`): once per wait of its body, at the wait, and once per call of its body that reaches a
    /// wait, at the call, the wait in `related`.
    #[test]
    fn an_atomic_function_waits_for_no_other_loop() {
        let direct =
            "fn hold(l: link, q: queue<f64>) -> (l: link, err: error) {\n    v, e1 = queue.dequeue(q, timeout: 1 s)\n    l = l\n    err = e1\n}\n";
        let said = waits_of(&["hold"], &[("hold", direct)]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].file.ends_with("meter/hold.lcf") && said[0].message.starts_with("`hold` is marked `atomic` and waits here"), "{said:?}");
        assert_eq!(said[0].node.as_ref().and_then(|node| node.name.as_deref()), Some("v"));
        assert!(said[0].related.is_empty(), "{said:?}");
        // Through two calls: once, at the call of `hold`, though `pull` waits twice; the chain from `hold` in the message.
        let said = waits_of(
            &["hold"],
            &[("hold", &holding("hold", "step")), ("step", "fn step(q: queue<f64>) -> (err: error) {\n    err = pull(q)\n}\n"), ("pull", PULL)],
        );
        assert_eq!(said.len(), 1, "{said:?}");
        let diagnostic = &said[0];
        // `e1 = step(q)`: line 7 of its file after the header, the two `use` lines and `fn`, column 10 after four spaces and `e1 = `.
        assert!(diagnostic.file.ends_with("meter/hold.lcf"), "{diagnostic:?}");
        assert_eq!(diagnostic.span.map(|span| (span.start.line, span.start.column)), Some((7, 10)), "{diagnostic:?}");
        assert_eq!((diagnostic.function.as_deref(), diagnostic.node.as_ref().and_then(|node| node.name.as_deref())), (Some("hold"), Some("e1")));
        assert!(
            diagnostic.message.contains("`queue.dequeue`") && diagnostic.message.ends_with(": `step` → `pull` → `queue.dequeue`"),
            "{diagnostic:?}"
        );
        // The first wait of `pull`: `v, e1 = queue.dequeue(…)`, line 7, column 13 after four spaces and `v, e1 = `.
        assert_eq!(diagnostic.related.len(), 1);
        assert!(diagnostic.related[0].file.ends_with("meter/pull.lcf"), "{diagnostic:?}");
        assert_eq!(diagnostic.related[0].span.map(|span| (span.start.line, span.start.column)), Some((7, 13)), "{diagnostic:?}");
        // Two calls that reach a wait, two diagnostics; a function that is not `atomic` and calls `pull` gets none.
        let twice =
            "fn hold(l: link, q: queue<f64>) -> (l: link, err: error) {\n    e1 = pull(q)\n    e2 = pull(q, err: e1)\n    l = l\n    err = e2\n}\n";
        let said = waits_of(&["hold"], &[("hold", twice), ("main", &holding("main", "pull")), ("pull", PULL)]);
        let lines: Vec<(bool, Option<u32>)> =
            said.iter().map(|diagnostic| (diagnostic.file.ends_with("meter/hold.lcf"), diagnostic.span.map(|span| span.start.line))).collect();
        assert_eq!(lines, [(true, Some(7)), (true, Some(8))], "{said:?}");
        // Not marked `atomic`, it may wait.
        assert!(waits_of(&[], &[("hold", &holding("hold", "pull")), ("pull", PULL)]).is_empty());
    }

    /// An `events` waits for another loop or for the operator, at any depth of an `atomic` function (spec 6.5, `LC4010`), even
    /// with a `timeout` arm alone; so does a call of a function that holds one.
    #[test]
    fn an_atomic_function_holds_no_events() {
        let direct = "fn hold(l: link) -> (l: link, n: i32) {\n    n = events {\n        timeout 1 s => yield 1\n    }\n    l = l\n}\n";
        let said = waits_of(&["hold"], &[("hold", direct)]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert_eq!(said[0].node.as_ref().and_then(|node| node.name.as_deref()), Some("n"), "{said:?}");
        let called = "fn hold(l: link) -> (l: link, n: i32) {\n    n = waiting()\n    l = l\n}\n";
        let waiting = "fn waiting() -> (n: i32) {\n    n = events {\n        timeout 1 s => yield 1\n    }\n}\n";
        let said = waits_of(&["hold"], &[("hold", called), ("waiting", waiting)]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].message.ends_with(": `waiting` → an `events`"), "{said:?}");
    }

    /// What does not wait is allowed (spec 8.1): `queue.new`, `queue.close`, `notifier.new`, `notifier.send`, `notifier.latest`;
    /// and a call through a reference is not followed.
    #[test]
    fn what_does_not_wait_is_allowed_in_an_atomic_function() {
        let calm = "fn hold(l: link, q: queue<f64>) -> (l: link, err: error) {\n    r, e1 = queue.new<f64>(capacity: 4)\n    e2 = queue.close(r, err: e1)\n    n = notifier.new(initial: 1.0)\n    e3 = notifier.send(n, 2.0, err: e2)\n    x = notifier.latest(n)\n    l = l\n    err = e3\n}\n";
        assert!(waits_of(&["hold"], &[("hold", calm)]).is_empty());
        let referenced = "fn hold(l: link, q: queue<f64>) -> (l: link, err: error) {\n    e1 = core.call(pull, q)\n    l = l\n    err = e1\n}\n";
        assert!(waits_of(&["hold"], &[("hold", referenced), ("pull", PULL)]).is_empty());
    }

    /// A cycle of calls ends (`LC2016` has its own word); a long chain keeps its ends in the message; each `atomic` function is
    /// said in its own file.
    #[test]
    fn the_walk_of_the_calls_is_bounded() {
        let a = "fn a(q: queue<f64>) -> (err: error) {\n    err = b(q)\n}\n";
        let b = "fn b(q: queue<f64>) -> (err: error) {\n    e1 = a(q)\n    v, e2 = queue.dequeue(q, timeout: 1 s, err: e1)\n    err = e2\n}\n";
        let said = waits_of(&["hold"], &[("hold", &holding("hold", "a")), ("a", a), ("b", b)]);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].message.ends_with(": `a` → `b` → `queue.dequeue`"), "{said:?}");
        // `c1` → … → `c12`, which waits: 12 functions after `hold`, more than the 6 shown, so the first three and the last two.
        let mut chain: Vec<(String, String)> = (1..12)
            .map(|step| (format!("c{step}"), format!("fn c{step}(q: queue<f64>) -> (err: error) {{\n    err = c{}(q)\n}}\n", step + 1)))
            .collect();
        chain.push(("c12".to_owned(), PULL.replace("fn pull", "fn c12")));
        chain.push(("hold".to_owned(), holding("hold", "c1")));
        let borrowed: Vec<(&str, &str)> = chain.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        let said = waits_of(&["hold"], &borrowed);
        assert_eq!(said.len(), 1, "{said:?}");
        assert!(said[0].message.ends_with(": `c1` → `c2` → `c3` → … → `c11` → `c12` → `queue.dequeue`"), "{said:?}");
        assert!(said[0].related[0].file.ends_with("meter/c12.lcf"), "{said:?}");
        // Names of an ordinary length: the 119 characters before the chain leave it 81, and the four of it, joined, take 96;
        // the function before the one that waits gives way to `…` (71), and the message keeps its 200 characters (190).
        let names = ["hold_the_instrument", "first_intermediate_step", "second_intermediate_step", "take_the_next_value"];
        let step = |name: &str, callee: &str| format!("fn {name}(q: queue<f64>) -> (err: error) {{\n    err = {callee}(q)\n}}\n");
        let (hold, first, second) = (holding(names[0], names[1]), step(names[1], names[2]), step(names[2], names[3]));
        let last = PULL.replace("fn pull", "fn take_the_next_value");
        let functions = [(names[0], hold.as_str()), (names[1], first.as_str()), (names[2], second.as_str()), (names[3], last.as_str())];
        let said = waits_of(&[names[0]], &functions);
        assert_eq!(said.len(), 1, "{said:?}");
        let message = &said[0].message;
        assert!(message.ends_with(": `first_intermediate_step` → … → `take_the_next_value` → `queue.dequeue`"), "{message}");
        assert_eq!(message.chars().count(), 190, "{message}");
        let many: Vec<(String, String)> = (0..20).map(|index| (format!("h{index:02}"), holding(&format!("h{index:02}"), "pull"))).collect();
        let mut functions: Vec<(&str, &str)> = many.iter().map(|(name, text)| (name.as_str(), text.as_str())).collect();
        functions.push(("pull", PULL));
        let marked: Vec<&str> = many.iter().map(|(name, _)| name.as_str()).collect();
        let said = waits_of(&marked, &functions);
        let files: Vec<&str> = said.iter().map(|diagnostic| diagnostic.file.as_str()).collect();
        let expected: Vec<String> = (0..20).map(|index| format!("h{index:02}.lcf")).collect();
        assert_eq!(files.len(), 20, "{said:?}");
        assert!(files.iter().zip(&expected).all(|(file, name)| file.ends_with(name.as_str())), "{files:?}");
    }

    /// A dependency's bodies are only read for a run (`docs/cli.md`, 6.1): its wait is said apart, to the run that reaches it.
    #[test]
    fn a_wait_in_a_dependency_is_said_to_the_run() {
        // `queue` is the library of the primitives, which only gives way to a library of its name.
        let dependency = Answering(|name: &str, _| {
            if name != "dep" {
                return Found::NotFound;
            }
            let files = vec![
                file("libs/dep/link.lct", LINK),
                file("libs/dep/hold.lcf", format!("labcraft 1\n\n{}", holding("hold", "pull")).as_bytes()),
                file("libs/dep/pull.lcf", format!("labcraft 1\n\nuse queue\n\n{PULL}").as_bytes()),
            ];
            Found::Library(LibrarySource { manifest: Some(Ok("resources = [\"link\"]\natomic = [\"hold\"]\n".to_owned())), ..library("dep", files) })
        });
        let root = || library("", vec![file("f.lcf", &uses(&["dep"]))]);
        assert!(!codes(root(), &dependency, &Limits::default()).contains(&"LC4010"));
        let checked = crate::check_for_run(root(), &dependency, &mut Interner::new(), &Limits::default());
        // At the call of the `atomic` function of the dependency, said apart: a run that never reaches `hold` goes on.
        assert_eq!(files_of(&checked.bodies), ["libs/dep/hold.lcf"]);
        assert!(files_of(&checked.report).is_empty());
        // An `atomic` function of the folder that calls a function of a dependency that waits: `check` does not read the body,
        // and a run says it in the file of the folder, where it is fixed.
        let waiting = Answering(|name: &str, _| {
            if name != "dep" {
                return Found::NotFound;
            }
            Found::Library(library("dep", vec![file("libs/dep/pull.lcf", format!("labcraft 1\n\nuse queue\n\n{PULL}").as_bytes())]))
        });
        let folder = || {
            let hold = format!("labcraft 1\n\nuse dep\nuse queue\n\n{}", holding("hold", "dep.pull"));
            let mut root = library("", vec![file("link.lct", LINK), file("hold.lcf", hold.as_bytes())]);
            root.manifest = Some(Ok("resources = [\"link\"]\natomic = [\"hold\"]\n".to_owned()));
            root
        };
        assert!(!codes(folder(), &waiting, &Limits::default()).contains(&"LC4010"));
        let checked = crate::check_for_run(folder(), &waiting, &mut Interner::new(), &Limits::default());
        assert_eq!(files_of(&checked.report), ["hold.lcf"]);
    }

    /// The files of the `LC4010` of a report.
    fn files_of(report: &labcraft_types::Report) -> Vec<&str> {
        report.diagnostics().iter().filter(|diagnostic| diagnostic.code() == Code::Lc4010).map(|diagnostic| diagnostic.file.as_str()).collect()
    }
}
