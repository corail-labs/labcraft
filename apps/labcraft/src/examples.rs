//! The examples of the start page (ide.md 10): the program files and the simulation files of `examples/` and of
//! `docs/rfc/`, built into the app, each opened as a copy in a folder the user chooses, never the files shipped with
//! LabCraft.

use std::path::Path;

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
}
