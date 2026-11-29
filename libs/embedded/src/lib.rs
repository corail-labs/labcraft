//! The libraries shipped with LabCraft, embedded at build time, so that `check` works in any folder and in the
//! WASM build (`docs/cli.md`, section 3). Apps and test harnesses depend on this crate; no crate of `crates/`
//! does (`cargo xtask libs`).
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

use labcraft_check::{Content, LibrarySource, Origin, SourceFile};
pub use labcraft_console::{Console, Sink};

/// A `.lcf` or `.lct` file of a library, as it is stored.
#[derive(Debug)]
pub struct File {
    pub name: &'static str,
    pub bytes: &'static [u8],
}

#[derive(Debug)]
pub struct Library {
    pub name: &'static str,
    /// The text of its `labcraft.toml`.
    pub manifest: &'static str,
    pub files: &'static [File],
    /// The simulation files under `sim/`, named `sim/bench.toml`.
    pub simulations: &'static [File],
}

include!(concat!(env!("OUT_DIR"), "/libraries.rs"));

impl Library {
    /// Its folder under `libs/` and `<labcraft>/`: its name, with `/` between the segments of a sub-library (`visa/sim` for
    /// `visa.sim`), as `engine::ShippedLibrary::folder` says it.
    pub fn folder(&self) -> String {
        self.name.replace('.', "/")
    }
}

/// The libraries shipped, as `engine` reads them: every app and harness that makes a session gives it these.
pub fn shipped() -> labcraft_engine::Shipped {
    let files = |files: &'static [File]| files.iter().map(|file| labcraft_engine::ShippedFile { name: file.name, bytes: file.bytes }).collect();
    labcraft_engine::Shipped::new(
        LIBRARIES
            .iter()
            .map(|library| labcraft_engine::ShippedLibrary {
                name: library.name,
                manifest: library.manifest,
                files: files(library.files),
                simulations: files(library.simulations),
            })
            .collect(),
    )
}

/// Every native library shipped with LabCraft (`docs/architecture.md`, 10.6), in one list for what gives a session its
/// libraries: `labcraft-cli` (`run` and `mcp`), the harness, the fuzz targets and the IDE; the web host gives none yet.
/// `visa`, `net`, `serial`, `console`, `file` and `results_log` (the native library of the examples). No crate of `crates/` may hold it (`cargo xtask libs`), so it is here, beside the declarations it goes with.
/// Its `console` keeps the lines for the report alone, which is what `labcraft-cli mcp`, the IDE and the harness want;
/// [`natives_with`] gives it the body of a host that shows them as they come (`labcraft-cli run`).
pub fn natives() -> Vec<std::sync::Arc<dyn labcraft_runtime::native::NativeLibrary>> {
    natives_with(Console::new())
}

/// [`natives`], with the `console` that a host made: its lines go to the sink of that host as they come, and to the report.
pub fn natives_with(console: Console) -> Vec<std::sync::Arc<dyn labcraft_runtime::native::NativeLibrary>> {
    vec![
        std::sync::Arc::new(labcraft_visa::Visa),
        std::sync::Arc::new(labcraft_net::Net),
        std::sync::Arc::new(labcraft_serial::Serial),
        std::sync::Arc::new(console),
        std::sync::Arc::new(labcraft_file::Files),
        std::sync::Arc::new(labcraft_results_log::ResultsLog),
    ]
}

/// Names are compared exactly, even on a file system that ignores case (`docs/cli.md`, section 3).
pub fn find(name: &str) -> Option<&'static Library> {
    LIBRARIES.iter().find(|library| library.name == name)
}

/// A shipped library as `check` reads it. Its files show as `<labcraft>/visa/close.lcf`, and those of a sub-library as
/// `<labcraft>/visa/sim/open.lcf` (`docs/cli.md`, section 1).
pub fn source(name: &str) -> Option<LibrarySource> {
    let library = find(name)?;
    let shown = format!("<labcraft>/{}", library.folder());
    let files = library
        .files
        .iter()
        .map(|file| SourceFile { shown: format!("{shown}/{}", file.name), content: Content::Bytes(Cow::Borrowed(file.bytes)) })
        .collect();
    Some(LibrarySource {
        files,
        manifest: Some(Ok(library.manifest.to_owned())),
        ..LibrarySource::new(library.name.to_owned(), shown, Origin::Shipped)
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;

    use super::*;

    #[test]
    fn the_libraries_are_those_of_the_folder() {
        let names: Vec<&str> = LIBRARIES.iter().map(|library| library.name).collect();
        assert_eq!(names, ["console", "file", "net", "scpi", "serial", "visa", "visa.sim"]);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        for library in LIBRARIES {
            let on_disk: BTreeSet<String> = std::fs::read_dir(root.join(library.folder()))
                .unwrap()
                .map(|entry| entry.unwrap().file_name().into_string().unwrap())
                .filter(|name| name.ends_with(".lcf") || name.ends_with(".lct"))
                .collect();
            let embedded: BTreeSet<String> = library.files.iter().map(|file| file.name.to_owned()).collect();
            assert_eq!(embedded, on_disk, "{}", library.name);
            // The name of its folder (docs/cli.md 3): `sim` for `visa.sim`.
            let own = library.name.rsplit('.').next().unwrap();
            assert!(library.manifest.contains(&format!("name = \"{own}\"")), "{}", library.name);
        }
        let visa = find("visa").unwrap();
        assert!(visa.simulations.iter().all(|file| file.name != "sim/labcraft.toml"), "the manifest of `visa.sim` is no simulation file");
        assert_eq!(visa.simulations.len(), 15);
    }

    #[test]
    fn a_sub_library_shows_under_the_folder_of_its_library() {
        let source = source("visa.sim").unwrap();
        assert_eq!(source.name, "visa.sim");
        assert!(source.files.iter().any(|file| file.shown == "<labcraft>/visa/sim/open.lcf"));
    }

    #[test]
    fn a_source_shows_where_its_files_come_from() {
        let source = source("visa").unwrap();
        assert_eq!((source.name.as_str(), source.origin), ("visa", Origin::Shipped));
        assert!(source.files.iter().any(|file| file.shown == "<labcraft>/visa/close.lcf"));
        assert!(source.manifest.is_some());
    }

    #[test]
    fn every_native_library_is_given() {
        let names: Vec<String> = natives().iter().map(|native| native.name().to_owned()).collect();
        assert_eq!(names, ["visa", "net", "serial", "console", "file", "results_log"]);
    }

    #[test]
    fn a_name_is_compared_exactly() {
        assert!(find("visa").is_some());
        assert!(find("VISA").is_none());
        assert!(find("embedded").is_none());
    }
}
