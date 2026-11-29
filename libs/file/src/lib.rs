//! L6: the native bodies of the library `file` (`libs/file/README.md`, `docs/io.md`, section 5): real files and folders, as
//! text or as bytes, in every mode and under `--sim` too. A relative path leads from the project; a run of an agent reaches
//! with no consent what is inside it and not under a hidden name, and the rest with the right of io.md 4, judged at each
//! call. Each call is atomic on its file within a run: it holds the keys of what it touches while its work runs, as the
//! `Blocking` work of the call (`docs/architecture.md`, 10.6), and holds nothing open after it.
//!
//! No crate of `crates/` depends on this one (`cargo xtask libs`): the apps link it and give it to the run.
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

use labcraft_runtime::native::{LibraryCode, LibraryRun, NativeLibrary, Start};

mod place;
mod run;
#[cfg(test)]
mod tests;
mod work;

pub use run::FileRun;

/// No file or folder at the path, or no folder on the way to it.
pub const NOT_FOUND: &str = "file.not_found";
/// Something at the path already: `rename` onto it, or a file where `create_folder` would make a folder.
pub const EXISTS: &str = "file.exists";
/// `delete` of a folder that holds something.
pub const NOT_EMPTY: &str = "file.not_empty";
/// The system refuses.
pub const DENIED: &str = "file.denied";

/// The codes of `file`: none, since it reads no section of a simulation file.
pub const CODES: &[LibraryCode] = &[];

/// The library `file`, as the run is given it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Files;

impl NativeLibrary for Files {
    fn name(&self) -> &str {
        "file"
    }

    fn codes(&self) -> &'static [LibraryCode] {
        CODES
    }

    fn start_run(&self, start: Start<'_>) -> Box<dyn LibraryRun> {
        Box::new(FileRun::new(start.library, start.context.clone()))
    }
}
