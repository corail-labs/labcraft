//! The examples of the start page (ide.md 10): the program files and the simulation files of `examples/` and of
//! `docs/rfc/`, built into the app, each opened as a copy, never the files shipped with LabCraft: in the documents of the
//! user ([`own_copy`]), or, where it cannot be there, in a folder they choose.

use std::path::{Path, PathBuf};

use craft_atomic::RenameRetry;
use kit_i18n::{Said, says};
use labcraft_cli::disk::Disk;
use labcraft_engine::CommandError;
use labcraft_ide::catalog::{EXAMPLES_FOLDER, EXAMPLES_MARK, Folder};

/// A folder built into the app.
#[derive(Debug)]
pub struct Bundled {
    pub name: &'static str,
    pub files: &'static [BundledFile],
}

#[derive(Debug)]
pub struct BundledFile {
    /// From the folder, with `/`.
    pub path: &'static str,
    pub bytes: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/bundled.rs"));

/// Whether the project at `folder` is a copy of the examples, however it is opened: from the start page, again from the
/// recent projects, or in a window of its own.
pub fn is_copy(folder: &Path) -> bool {
    folder.join(EXAMPLES_MARK.0).is_file()
}

/// Copies the folder of `example` into `folder`, which must be empty or not exist yet, and marks it as a project
/// (`.labcraft/`), so that a file of a folder in it opens the whole copy (`labcraft FILE`, cli.md 8), and as a copy of the
/// examples when it is one ([`is_copy`]).
pub fn copy(example: &Folder, folder: &Path) -> Result<(), CommandError> {
    let Some(bundled) = BUNDLED.iter().find(|bundled| bundled.name == example.folder) else {
        return Err(CommandError::internal(format!("no folder {} built in", example.folder)));
    };
    // Before anything is written: the copy could not be opened.
    crate::session::not_too_wide(folder)?;
    crate::session::make_new_folder(folder)?;
    for file in bundled.files {
        let path = folder.join(file.path);
        let written = path.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|()| std::fs::write(&path, file.bytes));
        if let Err(error) = written {
            return Err(CommandError::of("path.invalid", "folder", format!("{}: {error}", path.display())));
        }
    }
    labcraft_engine::runs::labcraft_folder(&Disk, folder).map_err(|why| CommandError::of("path.invalid", "folder", why))?;
    if example.folder == EXAMPLES_FOLDER {
        let mark = folder.join(EXAMPLES_MARK.0);
        std::fs::write(&mark, EXAMPLES_MARK.1).map_err(|error| CommandError::of("path.invalid", "folder", format!("{}: {error}", mark.display())))?;
    }
    Ok(())
}

/// The copy of a folder of examples in the documents of the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnCopy {
    pub folder: PathBuf,
    /// Made now, rather than found with what the user changed in it.
    pub made: bool,
}

/// The copy of `example` in `documents`, the folder of documents of the user when they have one: `LabCraft`, then a folder
/// that names the version, `examples 0.9.0`. Made the first time, and never written over: the copy found is given as it is.
/// What fails is said to the user, who then chooses a folder.
///
/// It is copied beside its place, then renamed, so that a copy cut in the middle is never taken for a whole one.
pub fn own_copy(example: &Folder, documents: Option<&Path>) -> Result<OwnCopy, Said> {
    let name = Said::kept_english(example.name);
    let Some(documents) = documents else {
        return Err(says!("{name}: no folder of documents was found, so choose an empty folder for the copy", name));
    };
    let last = example.folder.rsplit('/').next().unwrap_or(example.folder);
    let place = format!("{last} {}", labcraft_ide::VERSION);
    let parent = documents.join("LabCraft");
    let folder = parent.join(&place);
    if is_copy_of(example, &folder) {
        return Ok(OwnCopy { folder, made: false });
    }
    let failed = |why: Said| says!("{name}: {why}. Choose an empty folder for the copy", name = &name, why);
    if !is_free(&folder) {
        return Err(failed(says!("{folder} is there, and is no copy that LabCraft made", folder = folder.display())));
    }
    // What an earlier copy left is not taken away: another window can be writing it.
    let names = (1..=99).map(|at| parent.join(format!("{place}.unfinished-{}-{at}", std::process::id())));
    let Some(unfinished) = names.into_iter().find(|name| std::fs::symlink_metadata(name).is_err()) else {
        return Err(failed(says!("{folder} holds too many unfinished copies", folder = parent.display())));
    };
    let made = copy(example, &unfinished)
        .map_err(|error| Said::message(error.message))
        .and_then(|()| put(example, &unfinished, &folder).map_err(Said::as_it_is));
    // Gone already when it took its place.
    let _ = std::fs::remove_dir_all(&unfinished);
    made.map(|made| OwnCopy { folder, made }).map_err(failed)
}

/// The file that `folder`, a copy of `example`, opens on: that of its first example, or of its first function; of those that
/// the user renamed or deleted, the next one. None when it has no more any.
pub fn first(example: &Folder, folder: &Path) -> Option<String> {
    let bundled = BUNDLED.iter().filter(|bundled| bundled.name == example.folder).flat_map(|bundled| bundled.files);
    let functions = bundled.map(|file| file.path).filter(|path| path.ends_with(".lcf"));
    let mut files = example.holds.iter().map(|held| held.file).chain(functions);
    files.find(|file| folder.join(file).is_file()).map(str::to_owned)
}

/// Whether `folder` is a copy of `example`: the examples have their mark, the programs of the RFCs only that of a project.
fn is_copy_of(example: &Folder, folder: &Path) -> bool {
    if example.folder == EXAMPLES_FOLDER { is_copy(folder) } else { folder.join(".labcraft").is_dir() }
}

/// Whether a copy can take the place of `folder`: nothing is there, or an empty folder. A link is something, wherever it
/// leads: it would be taken away.
fn is_free(folder: &Path) -> bool {
    match std::fs::symlink_metadata(folder) {
        Ok(there) => there.is_dir() && std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_none()),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Gives the copy its name; false when another window made one meanwhile. Tried again for about a second: an antivirus or
/// the synchronisation of the documents can hold a file just written, and Windows then refuses to rename its folder.
fn put(example: &Folder, unfinished: &Path, folder: &Path) -> Result<bool, String> {
    let named = craft_atomic::retry_rename(RenameRetry { attempts: 6, first_delay_ms: 50 }, || {
        // Windows renames onto no folder, even an empty one; this takes away no other.
        let _ = std::fs::remove_dir(folder);
        std::fs::rename(unfinished, folder)
    });
    match named {
        Ok(()) => Ok(true),
        Err(_) if is_copy_of(example, folder) => Ok(false),
        Err(error) => Err(format!("{}: {error}", folder.display())),
    }
}

#[cfg(test)]
mod tests {
    use labcraft_ide::catalog::FOLDERS;

    use super::*;

    #[test]
    fn the_examples_and_the_programs_of_the_rfcs_are_built_in() {
        assert_eq!(BUNDLED.iter().map(|bundled| bundled.name).collect::<Vec<_>>(), ["examples", "docs/rfc"]);
        assert!(BUNDLED.iter().all(|bundled| !bundled.files.is_empty()));
        let built_in = |path: &str| BUNDLED.iter().flat_map(|bundled| bundled.files).any(|file| file.path == path);
        assert!(built_in("first_bench.toml") && built_in("soak_bench/supply.toml"), "the simulation files");
        assert!(!built_in("results_log/Cargo.toml"), "the manifest of a crate");
    }

    #[test]
    fn a_copy_goes_into_an_empty_folder_only() {
        let parent = std::env::temp_dir().join(format!("labcraft-example-{}", std::process::id()));
        let folder = parent.join("copy");
        assert!(!is_copy(&folder));
        copy(&FOLDERS[0], &folder).unwrap();
        assert!(is_copy(&folder));
        let first = &BUNDLED[0].files[0];
        assert_eq!(std::fs::read(folder.join(first.path)).unwrap(), first.bytes);
        assert_eq!(copy(&FOLDERS[0], &folder).unwrap_err().code, "path.exists");
        // A file of a folder of the copy opens the copy, not that folder alone: so does a window of its own (cli.md 8).
        let target = crate::target::resolve(&folder.join("soak_bench/soak_bench.lcf")).unwrap();
        assert_eq!((target.folder, target.file.as_deref()), (std::path::absolute(&folder).unwrap(), Some("soak_bench/soak_bench.lcf")));
        // The programs of the RFCs are no example to run: no bench is theirs.
        let rfcs = parent.join("rfcs");
        copy(&FOLDERS[1], &rfcs).unwrap();
        assert!(!is_copy(&rfcs));
        let _ = std::fs::remove_dir_all(&parent);
    }

    /// A folder of documents for a test, never that of the user.
    struct Documents(PathBuf);

    impl Documents {
        fn new(test: &str) -> Documents {
            let folder = std::env::temp_dir().join(format!("labcraft-documents-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Documents(folder)
        }

        /// What `LabCraft` holds, in order.
        fn held(&self) -> Vec<String> {
            let entries = std::fs::read_dir(self.0.join("LabCraft")).into_iter().flatten();
            let mut names: Vec<String> = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        }
    }

    impl Drop for Documents {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const VERSION: &str = env!("CARGO_PKG_VERSION");

    #[test]
    fn the_first_opening_makes_the_copy_in_the_documents() {
        let documents = Documents::new("first");
        let examples = own_copy(&FOLDERS[0], Some(&documents.0)).unwrap();
        assert_eq!(examples, OwnCopy { folder: documents.0.join("LabCraft").join(format!("examples {VERSION}")), made: true });
        assert!(is_copy(&examples.folder) && examples.folder.join("projectile.lcf").is_file());
        assert!(own_copy(&FOLDERS[1], Some(&documents.0)).unwrap().made);
        assert_eq!(documents.held(), [format!("examples {VERSION}"), format!("rfc {VERSION}")], "nothing else is left there");
    }

    #[test]
    fn a_copy_opened_again_keeps_what_the_user_changed() {
        let documents = Documents::new("again");
        for example in FOLDERS {
            let first = own_copy(example, Some(&documents.0)).unwrap().folder;
            let changed = first.join("mine.lcf");
            std::fs::write(&changed, "mine").unwrap();
            assert_eq!(own_copy(example, Some(&documents.0)), Ok(OwnCopy { folder: first, made: false }));
            assert_eq!(std::fs::read_to_string(&changed).unwrap(), "mine");
        }
        assert!(is_copy(&documents.0.join("LabCraft").join(format!("examples {VERSION}"))), "its mark is kept");
    }

    /// Opened again after the user renamed its first example, the copy opens all the same, on the next one.
    #[test]
    fn a_copy_opens_on_the_first_that_it_still_has() {
        let documents = Documents::new("first-gone");
        let examples = own_copy(&FOLDERS[0], Some(&documents.0)).unwrap().folder;
        assert_eq!(first(&FOLDERS[0], &examples).as_deref(), Some("projectile.lcf"));
        std::fs::rename(examples.join("projectile.lcf"), examples.join("ball.lcf")).unwrap();
        assert_eq!(first(&FOLDERS[0], &examples).as_deref(), Some("read_voltage.lcf"));
        assert!(!own_copy(&FOLDERS[0], Some(&documents.0)).unwrap().made);
        let rfcs = own_copy(&FOLDERS[1], Some(&documents.0)).unwrap().folder;
        assert_eq!(first(&FOLDERS[1], &rfcs).as_deref(), Some("check_power.lcf"));
        assert_eq!(first(&FOLDERS[1], &documents.0), None);
    }

    /// Two windows make the copy at the same time: the second one takes that of the first.
    #[test]
    fn the_copy_of_another_window_is_taken_as_it_is() {
        let documents = Documents::new("race");
        let place = own_copy(&FOLDERS[0], Some(&documents.0)).unwrap().folder;
        std::fs::write(place.join("mine.lcf"), "mine").unwrap();
        let second = documents.0.join("second");
        copy(&FOLDERS[0], &second).unwrap();
        assert_eq!(put(&FOLDERS[0], &second, &place), Ok(false));
        assert!(place.join("mine.lcf").is_file());
    }

    /// A copy cut in the middle, by an earlier LabCraft that stopped, is no copy: the next opening makes a whole one.
    #[test]
    fn a_copy_cut_in_the_middle_is_not_taken_for_a_whole_one() {
        let documents = Documents::new("cut");
        let cut = documents.0.join("LabCraft").join(format!("examples {VERSION}.unfinished-0-1"));
        std::fs::create_dir_all(&cut).unwrap();
        std::fs::write(cut.join("projectile.lcf"), "labcraft").unwrap();
        let made = own_copy(&FOLDERS[0], Some(&documents.0)).unwrap();
        assert!(made.made && is_copy(&made.folder));
        assert_ne!(std::fs::read_to_string(made.folder.join("projectile.lcf")).unwrap(), "labcraft");
    }

    /// A folder of the user under the name of the copy is left as it is, and an empty one is taken.
    #[test]
    fn a_folder_that_labcraft_did_not_make_is_not_touched() {
        let documents = Documents::new("other");
        let place = documents.0.join("LabCraft").join(format!("examples {VERSION}"));
        std::fs::create_dir_all(&place).unwrap();
        std::fs::write(place.join("notes.txt"), "mine").unwrap();
        let why = own_copy(&FOLDERS[0], Some(&documents.0)).unwrap_err();
        assert!(why.english().contains("Choose an empty folder"), "{why}");
        assert_eq!(std::fs::read_dir(&place).unwrap().count(), 1);
        assert_eq!(documents.held().len(), 1, "no copy is left beside it");
        std::fs::remove_file(place.join("notes.txt")).unwrap();
        assert!(own_copy(&FOLDERS[0], Some(&documents.0)).unwrap().made);
    }

    /// Documents that cannot be written, here a file in their place, or none at all: the user is told to choose a folder.
    #[test]
    fn without_documents_to_write_in_the_user_chooses_a_folder() {
        let documents = Documents::new("closed");
        let closed = documents.0.join("file");
        std::fs::write(&closed, "").unwrap();
        for documents in [None, Some(closed.as_path())] {
            let why = own_copy(&FOLDERS[0], documents).unwrap_err();
            assert!(why.english().contains("hoose an empty folder"), "{why}");
        }
    }
}
