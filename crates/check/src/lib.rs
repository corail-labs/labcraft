//! L3: name resolution, signatures, type and connection checking (`docs/architecture.md`, section 5).
//!
//! Passes 1 to 6: reading the files, finding the libraries that they use, what each library declares, the names of each body,
//! its types, its dataflow, and the `panel`, `layout`, `terminals`, `outline` and `icon` sections.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing,
    clippy::string_slice
)]
#![forbid(unsafe_code)]

use std::borrow::Cow;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use labcraft_format::{BodyOrders, canonical_orders};
use labcraft_graph::{Arg, Decl, File, Operand, PanelItem, SourceMap, UnitExpr};
use labcraft_types::panel::Press;
use labcraft_types::{CheckCounts, Diagnostic, FileCounts, Interner, Limits, Report, TypeTable, Unit, UnitError};

mod declare;
mod fields;
mod file_name;
mod literal;
mod load;
pub mod manifest;
pub mod mask;
mod nearest;
pub mod outline;
mod passed_in;
pub mod places;
pub mod primitive_blocks;
pub mod primitives;
mod reach;
mod resolved;
mod terminals;
mod uses;
mod written;

pub use declare::kept_by;
pub use declare::{Align, DeclaredFunction, DeclaredLibrary, DeclaredOutput, DeclaredParam, DeclaredType, Format as FieldFormat, LinkedFrom, Piece};
pub use declare::{ICON_GRIDS, ICON_STROKE, ICON_WIDTHS, MAX_ICON_SHAPES, PathSegment, icon_box, icon_grid, icon_refused, icon_width, path_segments};
pub use fields::{FIELD_DEPTH, Field, Fields, MOST_FIELDS};
pub use file_name::{case_key, kept_by_windows, stem};
pub use literal::{NoNotch, carry_is_no_notch, carry_keeps_its_type, literal_type};
pub use load::{LINKED, lost_by, read_shipped};
pub use passed_in::{MAX_PASSED_IN, PassedIn, passed_in};
pub use reach::{Reach, Refusal, Unresolved};
pub use resolved::{Coercion, Meaning, PlacedNotch, PlacedOutput, PrimitiveLibrary, Resolved, ResolvedCall, Terminal};
pub use terminals::{MAX_TERMINALS, Terminals, terminals};
pub use uses::{LineNames, MemberPlaces, Said, TypeName, TypeUses, UnresolvedPlaces, Use, User, Uses, Wanted, Word};
pub use written::Written;

/// Which rules of `docs/cli.md`, section 3, a library follows when it uses another: a library shipped with LabCraft
/// sees only the primitives and the others that are shipped.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Origin {
    Project,
    Shipped,
}

/// How `use` finds a library beyond the folder given: the caller decides, since only an app touches the file system.
pub trait Libraries {
    /// `name` is normalized (R-20), with its segments separated by `.`. With [`Origin::Shipped`], only a library
    /// shipped with LabCraft can answer. What comes back is read for its signatures: its `sub_libraries` are ignored,
    /// since `use a.b` asks for `a.b` by name.
    fn find(&self, name: &str, by: Origin) -> Found;

    /// The library at `rest`, the names of the folders down from `place`, itself when there is none: `place` is that of a
    /// library that this host gave ([`LibrarySource::place`]). Its files are shown under `shown`, the name of `place` in
    /// reports. For the name that a library gives itself (spec 4.2), and for the libraries of `dependencies` (4.3).
    fn under(&self, _place: &Path, _rest: &[&str], _shown: &str) -> Found {
        Found::NotFound
    }

    /// Where the `path` of an entry of `dependencies` leads from `place`, the folder of its manifest (spec 4.3).
    fn linked(&self, _place: &Path, _path: &str) -> Linked {
        Linked::Nowhere("this host reads no other folder".to_owned())
    }

    /// What a host knows of the panic that was just caught, such as where it happened, which only a panic hook can see.
    fn last_panic(&self) -> Option<String> {
        None
    }

    /// The names of the libraries that this host knows for `by`, normalized with `.` between segments, for suggesting
    /// the nearest name on `LC2004`.
    fn known(&self, _by: Origin) -> Vec<String> {
        Vec::new()
    }
}

#[derive(Debug)]
pub enum Found {
    Library(Box<LibrarySource>),
    NotFound,
    /// The `LC0001` to report.
    Unreadable(Box<Diagnostic>),
}

/// What a path of `dependencies` leads to.
#[derive(Debug)]
pub enum Linked {
    /// This folder, whatever it holds, and how to say where it is.
    Folder { place: PathBuf, leads_to: String },
    /// No folder that this host can read: why, in one line, with where it leads.
    Nowhere(String),
}

/// A folder above a library found outside the folder given, for what its manifest says to the files below it.
#[derive(Debug)]
pub struct Holder {
    pub place: PathBuf,
    pub shown: String,
    pub manifest: Option<Result<String, Box<str>>>,
}

/// A library as its host found it, with the files of its folder and no others.
#[derive(Debug)]
pub struct LibrarySource {
    /// The name of its folder, as found: empty for the folder given to `check`.
    pub name: String,
    /// The folder as reports show it.
    pub shown: String,
    /// Where it is for its host, which gets it back in [`Libraries::under`] and [`Libraries::linked`]; empty for a library
    /// shipped with LabCraft.
    pub place: PathBuf,
    /// The folders that hold it, the nearest first, up to where its host stopped looking: none for a sub-library of the folder
    /// given, whose holders are there.
    pub holders: Vec<Holder>,
    pub files: Vec<SourceFile>,
    /// The text of `labcraft.toml` (`docs/cli.md`, section 3). A folder that has one is a library, whatever else it holds.
    /// `Err` says in one line why the host could not read it (not UTF-8, over
    /// `--max-file-size`, an error of the system), and `check` says it, `LC0105` or `LC0106` by what the library declares.
    pub manifest: Option<Result<String, Box<str>>>,
    pub sub_libraries: Vec<LibrarySource>,
    pub origin: Origin,
    /// What the host met while gathering these files: a warning on a folder, a file it could not read.
    pub report: Report,
    /// Every file of it is also in a folder that the run checks, and says there what it has to say. Reading it here
    /// can still find a cycle, since a dependency does not resolve its `use` lines as a sub-library does.
    pub checked_elsewhere: bool,
}

impl LibrarySource {
    /// With no files, no sub-libraries and nothing to say yet.
    pub fn new(name: String, shown: String, origin: Origin) -> Self {
        LibrarySource {
            name,
            shown,
            place: PathBuf::new(),
            holders: Vec::new(),
            files: Vec::new(),
            manifest: None,
            sub_libraries: Vec::new(),
            origin,
            report: Report::new(0),
            checked_elsewhere: false,
        }
    }
}

#[derive(Debug)]
pub struct SourceFile {
    /// Its path as reports show it, with its extension. Its last segment, after a `/` or a `\`, is the name of the file,
    /// which must be that of what the file declares (R-22): a host that shows something else gets `LC2023`.
    pub shown: String,
    pub content: Content,
}

#[derive(Debug)]
pub enum Content {
    /// A shipped file is embedded in the program, so it costs no copy.
    Bytes(Cow<'static, [u8]>),
    /// A shipped file that its host has already read, so that a session does not read it again at each check (#431).
    Read(Arc<ReadFile>),
    /// Its host could not read it and has said so in `diagnostics`: it exists, and what it declares stays unknown.
    Unread,
}

impl Content {
    /// Its bytes, when its host could read it.
    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Content::Bytes(bytes) => Some(bytes),
            Content::Read(file) => Some(file.bytes),
            Content::Unread => None,
        }
    }
}

/// A shipped file as [`read_shipped`] read it. `check` takes what was read when the interner it is given is a copy of
/// the one that `read_shipped` froze, and reads the bytes otherwise, as it reads a file that is not shipped.
#[derive(Debug)]
pub struct ReadFile {
    bytes: &'static [u8],
    /// `None` when reading it panicked: `check` reads it again, and says `LC0099` on it.
    read: Option<labcraft_format::Read>,
    /// The [`labcraft_types::Frozen::id`] of the interner that made the names of `read`.
    names: u64,
}

impl ReadFile {
    /// What it declares, in the names of the interner that [`read_shipped`] froze; `None` when it did not read.
    pub fn file(&self) -> Option<&labcraft_graph::File> {
        self.read.as_ref()?.file.as_ref()
    }
}

/// What the layers above read, so that they never resolve again.
#[derive(Debug)]
pub struct Checked {
    /// Unfinished: the caller merges the reports of all its folders, then calls `Report::finish`.
    pub report: Report,
    /// The errors of the dependencies, the only thing of theirs that a run says. A caller with several folders merges
    /// each one once, by `shown`: a dependency says the same whoever reads it.
    pub dependencies: Vec<DependencyReport>,
    pub counts: CheckCounts,
    /// The files that read, of the folder given and its sub-libraries, and for a run those of every library it uses. Dropping
    /// one takes the stack that reading it did.
    pub files: Vec<CheckedFile>,
    pub types: TypeTable,
    /// What each library of the run declares, dependencies included.
    pub libraries: Vec<DeclaredLibrary>,
    /// For a run, what the bodies of the dependencies say, which the report does not: a run says it only of the files it
    /// reaches (`docs/cli.md`, 6.1), and `check` never. One report for all of them, bounded as one; its counts by file are
    /// complete. Empty for a check that is not for a run.
    pub bodies: Report,
    /// Made by [`check_for_run`]: the files of every library are in `files`, and [`Checked::reach`] can follow them.
    pub for_run: bool,
    /// A budget of work or a limit made a pass say less than it would have: past them, what is said can depend on the order of
    /// the lines and entries, which `fmt` changes. Nothing that a user sees; the fuzzing of `check` reads it.
    pub cut_short: bool,
    /// The files of the folder given and its sub-libraries that `check` left out as the blocks of the primitives
    /// (spec A.1, A.2), by their name in reports: no program, so nothing to draw or run.
    pub block_files: Vec<String>,
    /// Total nearest-name comparison work (`query_len * candidate_len`) spent by this check.
    #[cfg(test)]
    pub(crate) nearest_work: usize,
}

#[derive(Debug)]
pub struct DependencyReport {
    /// The folder of the dependency, as reports show it; for what an entry of `dependencies` says, its manifest and the name
    /// of the entry. Two folders given can have two libraries of one name: a [`linked`](DependencyReport::linked) one is
    /// told apart by what it says too.
    pub shown: String,
    pub linked: bool,
    pub report: Report,
}

#[derive(Debug)]
pub struct CheckedFile {
    pub shown: String,
    pub file: File,
    pub source_map: SourceMap,
    /// What each path, call and bracket of it means.
    pub resolved: Resolved,
    /// Its library, by its index in `Checked::libraries`.
    pub library: u32,
    /// For a run, the canonical order of every body of its function, found in one walk (spec 5.2): `None` for a type, an
    /// `extern` declaration, or a check that is not for a run.
    pub orders: Option<BodyOrders>,
    /// Its errors and warnings when `check` ended, complete whatever the reports list: what the report says of it, what its
    /// library says when it is a dependency, and what its body said apart (`Checked::bodies`).
    pub counts: FileCounts,
}

/// Checks a folder and its sub-libraries (`docs/cli.md`, section 3). `root` includes its sub-libraries, which are
/// checked even if nothing uses them. A dependency is read for what it declares.
///
/// It takes the stack that `format::read` does: see `format::STACK_SIZE`.
pub fn check(root: LibrarySource, libraries: &dyn Libraries, names: &mut Interner, limits: &Limits) -> Checked {
    check_with(root, libraries, names, limits, false)
}

/// What a run needs before it is lowered (`docs/architecture.md`, 10.1): [`check`], and also the bodies of every library
/// that the folder uses, resolved and typed as the folder is, with the canonical order of every body. What a body of a
/// dependency says stays apart ([`Checked::bodies`]), for the run that reaches it, so the report says
/// what [`check`] would. [`Checked::reach`] gives what a run of one function reaches.
pub fn check_for_run(root: LibrarySource, libraries: &dyn Libraries, names: &mut Interner, limits: &Limits) -> Checked {
    check_with(root, libraries, names, limits, true)
}

fn check_with(root: LibrarySource, libraries: &dyn Libraries, names: &mut Interner, limits: &Limits, for_run: bool) -> Checked {
    let mut report = Report::for_limits(limits);
    let mut nearest_budget = nearest::Budget::new();
    let (mut loaded, unreadable, block_files) = load::load(root, libraries, names, limits, &mut report, &mut nearest_budget);
    let mut declared = declare::declare(&mut loaded, libraries, names, limits, &mut report, for_run, &mut nearest_budget);
    let dependencies = load::dependency_reports(&mut loaded, unreadable);
    let mut counts = CheckCounts::default();
    let mut files = Vec::new();
    // By library, the index in `files` of each of its files, `None` for one that is not there.
    let mut places: Vec<Vec<Option<u32>>> = Vec::with_capacity(loaded.len());
    for (index, (library, resolved)) in loaded.into_iter().zip(declared.resolved).enumerate() {
        let kept = library.checked || for_run;
        let mut at = Vec::with_capacity(library.files.len());
        if library.checked {
            counts.libraries += 1;
        }
        let library_index = u32::try_from(index).unwrap_or(u32::MAX);
        for (file, resolved) in library.files.into_iter().zip(resolved) {
            let Some(mut model) = file.model else {
                at.push(None);
                continue;
            };
            if !kept {
                // The file goes, its icon stays with the declaration of its function, which every call draws (spec 11.1):
                // moved, not copied.
                let name = match &model.file.decl {
                    Decl::Function(function) => Some(function.name),
                    Decl::Extern(function) => Some(function.name),
                    Decl::Type(_) => None,
                };
                let local = u32::try_from(at.len()).ok();
                if let Some(function) = name.and_then(|name| declared.libraries.get_mut(index).and_then(|library| library.functions.get_mut(&name)))
                    && function.file == local
                {
                    // One that would not be drawn is not kept (11.1).
                    function.icon = model.file.icon.take().filter(|icon| icon_refused(icon, names).is_none());
                    function.terminals = model.file.terminals.take();
                    function.outline = model.file.outline.take();
                }
                at.push(None);
                continue;
            }
            if library.checked {
                match model.file.decl {
                    Decl::Function(_) | Decl::Extern(_) => counts.functions += 1,
                    Decl::Type(_) => counts.types += 1,
                }
            }
            let orders = match &model.file.decl {
                Decl::Function(function) if for_run => Some(canonical_orders(&function.body, &function.signature, names)),
                _ => None,
            };
            at.push(u32::try_from(files.len()).ok());
            files.push(CheckedFile {
                shown: file.shown,
                file: model.file,
                source_map: model.source_map,
                resolved,
                library: library_index,
                orders,
                counts: FileCounts::default(),
            });
        }
        places.push(at);
    }
    // From the index of a file in its library to its index in `files`.
    for (library, at) in declared.libraries.iter_mut().zip(&places) {
        let place = |local: u32| at.get(local as usize).copied().flatten();
        for function in library.functions.values_mut() {
            function.file = function.file.and_then(place);
        }
        library.type_files = library.type_files.iter().filter_map(|(name, local)| Some((*name, place(*local)?))).collect();
    }
    // The counts of each file, from one table of what the dependencies say: looking through each of them for each file
    // would be quadratic in a run that uses many.
    let mut said: HashMap<&str, FileCounts> = HashMap::new();
    for (file, more) in dependencies.iter().flat_map(|dependency| dependency.report.file_counts()).chain(declared.bodies.file_counts()) {
        add(said.entry(file).or_default(), more);
    }
    for file in &mut files {
        let mut counts = report.counts_of(&file.shown);
        if let Some(more) = said.get(file.shown.as_str()) {
            add(&mut counts, *more);
        }
        file.counts = counts;
    }
    drop(said);
    Checked {
        report,
        dependencies,
        counts,
        files,
        types: declared.types,
        libraries: declared.libraries,
        bodies: declared.bodies,
        for_run,
        cut_short: declared.cut_short,
        block_files,
        #[cfg(test)]
        nearest_work: nearest_budget.used(),
    }
}

/// The unit that a written unit means (spec 3.3), as `check` reads it.
pub fn unit_of(expr: &UnitExpr, names: &Interner) -> Result<Unit, UnitError> {
    declare::unit_of(expr, names)
}

/// What `check` says of a written unit that [`unit_of`] refuses, an unknown name or a unit out of bounds; its code is
/// [`UnitError::code`].
pub fn unit_mistake(error: &UnitError) -> String {
    declare::unit_mistake(error)
}

/// The text of a string literal, as it runs: its escapes read (14.1).
pub fn read_escapes(text: &str) -> Cow<'_, str> {
    declare::read_escapes(text)
}

/// How a `button` reads a press, from the word of its first `mode:` (spec 10); `None` for an element of another kind. A `mode:` that
/// `check` refuses (`LC5022`) reads as the default.
pub fn press_of(item: &PanelItem, names: &Interner) -> Option<Press> {
    let word = first_argument(item, labcraft_types::panel::MODE.name, names).and_then(|value| mode_word(value, names));
    labcraft_types::panel::press(names.resolve(item.kind), word)
}

/// How many points the history of an element keeps, from its first `history:` (spec 10); `None` for a kind that keeps none. A
/// `history:` that is no integer within its bounds, which `check` warns of (`LC5021`), reads as the default.
pub fn history_of(item: &PanelItem, names: &Interner) -> Option<usize> {
    let written = first_argument(item, "history", names).and_then(|value| integer_written(value, names));
    labcraft_types::panel::history(names.resolve(item.kind), written)
}

/// The format of a field of `string.format` that the first `format:` of an element writes (spec 10, 5.4), its escapes read;
/// `None` for a kind that takes none, and for one that `check` warns of (`LC5021`), which is drawn as if it were not written.
pub fn format_of(item: &PanelItem, resolved: &Resolved, names: &Interner) -> Option<String> {
    let kind = labcraft_types::panel::kind(names.resolve(item.kind))?;
    let argument = kind.arguments.iter().find(|argument| argument.takes == labcraft_types::panel::Takes::Format)?;
    let Operand::Text(_, text) = first_argument(item, argument.name, names)? else { return None };
    let format = read_escapes(text).into_owned();
    (!resolved.format_refused(item.id) && declare::format_mistake(&format).is_none()).then_some(format)
}

/// The unit that the first `format:` of an element names, as it is written (`mV` of `".2 mV"`): the unit the runtime shows its
/// value in (spec 10, 5.4); `None` when it names none, and for a format that `check` warns of (`LC5021`), which is drawn as if
/// it were not written.
pub fn format_unit_of(item: &PanelItem, resolved: &Resolved, names: &Interner) -> Option<String> {
    let format = format_of(item, resolved, names)?;
    declare::format_unit(&format).map(str::to_owned)
}

/// An integer written without a unit, as its sign and its digits; `None` for anything else.
pub(crate) fn integer_written<'n>(value: &Operand, names: &'n Interner) -> Option<(bool, &'n str)> {
    let Operand::Number(_, numeral, None) = value else { return None };
    let labcraft_graph::NumeralKind::Int(text) = numeral.kind else { return None };
    Some((numeral.negative, names.resolve(text)))
}

/// The first argument of this name of a panel element, which is the one that counts (spec 10).
pub(crate) fn first_argument<'i>(item: &'i PanelItem, name: &str, names: &Interner) -> Option<&'i Operand> {
    item.args.iter().flatten().find_map(|arg| match arg {
        Arg::Value { name: Some(own), value, .. } if names.resolve(*own) == name => Some(value),
        _ => None,
    })
}

/// The word that an argument such as `mode:` writes, when it is a word; whether the argument takes it is another question.
pub(crate) fn mode_word<'n>(value: &Operand, names: &'n Interner) -> Option<&'n str> {
    match value {
        Operand::Path(path) if path.rest.is_empty() => Some(names.resolve(path.first)),
        _ => None,
    }
}

/// The fields of a `string.format` template whose escapes are read, each once, in the order they first appear: the order
/// of the free terminals of its node (5.4).
pub fn template_fields(text: &str) -> Vec<String> {
    declare::template_fields(text)
}

/// The fields of a `string.format` template whose escapes are read, as [`template_fields`] gives them, or the message of
/// the first mistake that `check` says of it (R-12).
pub fn template_read(text: &str) -> Result<Vec<String>, String> {
    declare::template_read(text)
}

/// The parts of a `string.format` template whose escapes are read, in order, as the runtime writes them out (5.4): text, and
/// each field with every part of its format, read as `check` reads it. `None` for a template that `check` refuses.
pub fn template_pieces(text: &str) -> Option<Vec<Piece<'_>>> {
    declare::template_pieces(text)
}

fn add(counts: &mut FileCounts, more: FileCounts) {
    counts.errors = counts.errors.saturating_add(more.errors);
    counts.warnings = counts.warnings.saturating_add(more.warnings);
}

impl Checked {
    /// Whether a library this check read replaces the primitive library `library`: only one that gives way can be
    /// replaced, by a library of its name (`docs/cli.md`, section 3, rule 1).
    pub fn replaces(&self, library: PrimitiveLibrary) -> bool {
        library.gives_way() && self.libraries.iter().any(|found| found.seen && found.called == library.as_str())
    }

    /// [`Checked::replaces`], for a file of the library `from`.
    pub fn replaces_in(&self, from: u32, library: PrimitiveLibrary) -> bool {
        let imported = self.libraries.get(from as usize).is_some_and(|from| from.imports.contains_key(library.as_str()));
        library.gives_way() && (imported || self.replaces(library))
    }

    /// [`CheckedFile::counts`] of the file at this index of `files`.
    pub fn counts_of(&self, file: usize) -> FileCounts {
        self.files.get(file).map_or_else(FileCounts::default, |file| file.counts)
    }
}
