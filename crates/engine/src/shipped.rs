//! The libraries shipped with LabCraft, as the app gives them: `engine` sees no crate that embeds them
//! (`cargo xtask libs`), so the app hands it their files (`labcraft-libs`). They read as `<labcraft>/visa/close.lcf`
//! (`docs/cli.md`, section 1), and are never written (`docs/commands.md`, section 2).

use std::fmt;
use std::sync::{Arc, OnceLock};

use labcraft_check::{Content, LibrarySource, Origin, ReadFile, SourceFile};
use labcraft_types::{Frozen, Interner};

use crate::functions::Entry;

/// How a shipped file is named in reports and in the paths of commands.
pub const PREFIX: &str = "<labcraft>/";

/// Whether a path, as reports and commands give it, is a file of a shipped library (`<labcraft>/visa/open.lcf`).
pub fn is_shipped_file(path: &str) -> bool {
    path.starts_with(PREFIX)
}

#[derive(Clone, Copy, Debug)]
pub struct ShippedFile {
    /// Its path under the folder of its library: `close.lcf`, `sim/bench.toml`.
    pub name: &'static str,
    pub bytes: &'static [u8],
}

#[derive(Clone, Debug)]
pub struct ShippedLibrary {
    pub name: &'static str,
    /// The text of its `labcraft.toml`.
    pub manifest: &'static str,
    /// Its `.lcf` and `.lct` files.
    pub files: Vec<ShippedFile>,
    /// The simulation files it ships, under `sim/`.
    pub simulations: Vec<ShippedFile>,
}

#[derive(Clone, Debug, Default)]
pub struct Shipped {
    libraries: Vec<ShippedLibrary>,
    /// Every file read once, at the first check, for this value and its clones (#431).
    read: Arc<OnceLock<ReadAll>>,
    /// What `functions.list` gives of them, made once from `read` (#439).
    entries: Arc<OnceLock<Vec<Entry>>>,
}

/// The files of the libraries, by library and by file in their order, as `check::read_shipped` read them.
struct ReadAll {
    names: Frozen,
    files: Vec<Vec<Arc<ReadFile>>>,
}

impl fmt::Debug for ReadAll {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadAll").field("names", &self.names.id()).finish_non_exhaustive()
    }
}

impl Shipped {
    pub fn new(mut libraries: Vec<ShippedLibrary>) -> Shipped {
        libraries.sort_by_key(|library| library.name);
        for library in &mut libraries {
            library.files.sort_by_key(|file| file.name);
            library.simulations.sort_by_key(|file| file.name);
        }
        Shipped { libraries, read: Arc::default(), entries: Arc::default() }
    }

    /// Each library with its files as they were read once, and a copy of the interner that made their names.
    pub(crate) fn read_libraries(&self) -> (Interner, impl Iterator<Item = (&ShippedLibrary, &[Arc<ReadFile>])>) {
        let read = self.read_all();
        (read.names.copy(), self.libraries.iter().zip(read.files.iter().map(Vec::as_slice)))
    }

    /// The entries of `functions.list` for the shipped libraries, made at the first call for this value and its clones.
    pub(crate) fn entries(&self) -> &[Entry] {
        self.entries.get_or_init(|| crate::functions::shipped_entries(self))
    }

    /// The interner a check starts from, so that it takes the files of [`Shipped::source`] as they are already read.
    pub fn names(&self) -> Interner {
        self.read_all().names.copy()
    }

    /// The first call reads every file: a few milliseconds.
    fn read_all(&self) -> &ReadAll {
        self.read.get_or_init(|| {
            let files = self.libraries.iter().map(|library| library.files.iter().map(|file| file.bytes).collect()).collect();
            let (names, files) = labcraft_check::read_shipped(files);
            ReadAll { names, files }
        })
    }

    /// In the order of their names.
    pub fn libraries(&self) -> &[ShippedLibrary] {
        &self.libraries
    }

    /// Names are compared exactly, even on a file system that ignores case (`docs/cli.md`, section 3).
    pub fn find(&self, name: &str) -> Option<&ShippedLibrary> {
        self.libraries.iter().find(|library| library.name == name)
    }

    /// A shipped library as `check` reads it.
    pub fn source(&self, name: &str) -> Option<LibrarySource> {
        let (library, read) = self.libraries.iter().zip(&self.read_all().files).find(|(library, _)| library.name == name)?;
        let shown = library.shown();
        let files = library
            .files
            .iter()
            .zip(read)
            .map(|(file, read)| SourceFile { shown: format!("{shown}/{}", file.name), content: Content::Read(Arc::clone(read)) })
            .collect();
        Some(LibrarySource {
            files,
            manifest: Some(Ok(library.manifest.to_owned())),
            ..LibrarySource::new(library.name.to_owned(), shown, Origin::Shipped)
        })
    }

    /// The manifest of a shipped library by its name in reports, `<labcraft>/visa/labcraft.toml`: the built-in text.
    pub fn manifest_file(&self, shown: &str) -> Option<&'static str> {
        let folder = shown.strip_prefix(PREFIX)?.strip_suffix(crate::walk::MANIFEST)?.strip_suffix('/')?;
        self.libraries.iter().find(|library| library.folder() == folder).map(|library| library.manifest)
    }

    /// The library whose folder holds this file, by its name in reports, its sub-libraries apart: `<labcraft>/visa/open.lcf`
    /// is of `visa`, `<labcraft>/visa/sim/open.lcf` of `visa.sim`.
    pub fn library_of_file(&self, shown: &str) -> Option<&ShippedLibrary> {
        let (folder, _) = shown.strip_prefix(PREFIX)?.rsplit_once('/')?;
        self.libraries.iter().find(|library| library.folder() == folder)
    }

    /// A file by its name in reports, `<labcraft>/visa/sim/bench.toml`: a program or a simulation file.
    pub fn file(&self, shown: &str) -> Option<&'static [u8]> {
        let path = shown.strip_prefix(PREFIX)?;
        // `visa/sim/open.lcf` is a file of `visa.sim`, `visa/sim/bench.toml` a simulation file of `visa`.
        self.libraries.iter().find_map(|library| {
            let name = path.strip_prefix(library.folder().as_str())?.strip_prefix('/')?;
            library.files.iter().chain(&library.simulations).find(|file| file.name == name).map(|file| file.bytes)
        })
    }
}

impl ShippedLibrary {
    /// Its folder under `<labcraft>/`: its name, with `/` between the segments of a sub-library (`visa/sim` for `visa.sim`).
    pub fn folder(&self) -> String {
        self.name.replace('.', "/")
    }

    /// Its folder as reports show it: `<labcraft>/visa/sim`.
    pub fn shown(&self) -> String {
        format!("{PREFIX}{}", self.folder())
    }

    /// A file of it as reports show it: `<labcraft>/visa/open.lcf`.
    pub fn shown_file(&self, name: &str) -> String {
        format!("{}/{name}", self.shown())
    }
}

#[cfg(test)]
mod tests {
    use labcraft_types::Limits;

    use super::*;

    /// #431: every check of a session gets the files of a shipped library as they were read the first time.
    #[test]
    fn a_shipped_library_is_read_once_for_a_value_and_its_clones() {
        let file = ShippedFile { name: "open.lcf", bytes: b"labcraft 1\n\nfn open() -> () {}\n" };
        let shipped = Shipped::new(vec![ShippedLibrary { name: "visa", manifest: "", files: vec![file], simulations: Vec::new() }]);
        let clone = shipped.clone();
        let read = |shipped: &Shipped| {
            let files = shipped.source("visa").map(|source| source.files).unwrap_or_default();
            let [SourceFile { shown, content: Content::Read(read) }] = files.as_slice() else { panic!("{files:?}") };
            assert_eq!(shown, "<labcraft>/visa/open.lcf");
            Arc::clone(read)
        };
        let first = read(&shipped);
        assert!(Arc::ptr_eq(&first, &read(&shipped)), "read once");
        assert!(Arc::ptr_eq(&first, &read(&clone)), "and once for its clones");
        let names = shipped.names().copied_from();
        assert!(names.is_some());
        assert_eq!(clone.names().copied_from(), names);
        assert_ne!(Shipped::new(Vec::new()).names().copied_from(), names, "another value reads its own");
    }

    /// #439: `functions.list` makes the entries of the shipped libraries once for a value and its clones.
    #[test]
    fn the_entries_of_the_shipped_libraries_are_made_once() {
        let file = ShippedFile { name: "open.lcf", bytes: b"labcraft 1\n\nfn open() -> () {}\n" };
        let shipped = Shipped::new(vec![ShippedLibrary { name: "visa", manifest: "", files: vec![file], simulations: Vec::new() }]);
        let clone = shipped.clone();
        let entries = shipped.entries();
        assert_eq!(entries.iter().map(|entry| entry.name.as_str()).collect::<Vec<_>>(), ["visa.open"]);
        assert!(std::ptr::eq(entries, shipped.entries()), "made once");
        assert!(std::ptr::eq(entries, clone.entries()), "and once for its clones");
    }

    /// The checks of a session and of a drawing start from the names of [`Shipped`], or they would read its files again.
    #[test]
    fn a_check_starts_from_the_names_of_the_shipped_libraries() {
        use std::path::PathBuf;

        use crate::folders::{Folders, check_folders_keeping};

        let file = ShippedFile { name: "open.lcf", bytes: b"labcraft 1\n\nfn open() -> () {}\n" };
        let library = ShippedLibrary { name: "visa", manifest: "name = \"visa\"\nversion = \"0.1.0\"\n", files: vec![file], simulations: Vec::new() };
        let shipped = Shipped::new(vec![library]);
        let memory = crate::Memory::new();
        memory.put("/p/uses.lcf", "labcraft 1\n\nuse visa\n\nfn uses() -> () {\n    visa.open()\n}\n");
        let (root, limits) = (PathBuf::from("/p"), Limits::default());
        let folders = Folders { folders: std::slice::from_ref(&root), lib_paths: &[], current: Some(root.clone()), limits: &limits };
        let names = shipped.names().copied_from();
        let checked = check_folders_keeping(&memory, &shipped, &folders, true, false);
        assert_eq!(checked.report.errors(), 0, "{:?}", checked.report.diagnostics());
        assert_eq!(checked.checked.iter().map(|(_, interner)| interner.copied_from()).collect::<Vec<_>>(), [names]);
        let drawn = crate::drawings::load(&memory, &shipped, &root, &[], &limits, Some(&root));
        assert_eq!(drawn.report.errors(), 0, "{:?}", drawn.report.diagnostics());
        assert_eq!(drawn.names.copied_from(), names);
    }
}
