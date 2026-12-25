//! The IDE in the browser (`docs/architecture.md`, 12.9): the same window as `apps/labcraft`, the one of `ide`, its
//! session of `engine` in a Web Worker, which a trap of WASM can stop without stopping the page, on a project in memory.
//!
//! The library is what both ends need, and what is tested without a browser: what they say to each other
//! ([`protocol`]), what the worker does ([`host`]), what the page knows of its worker and does when it traps
//! ([`supervisor`]), the walk of a folder dropped on the page ([`folder`]), its address ([`link`]), the zip of
//! `Download` ([`archive`]), the folders it bundles. The page and the worker themselves, in the browser only, carry
//! bytes and draw.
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

pub mod archive;
pub mod folder;
pub mod host;
pub mod link;
#[cfg(target_arch = "wasm32")]
pub mod page;
pub mod protocol;
pub mod supervisor;
#[cfg(target_arch = "wasm32")]
pub mod worker;

use protocol::{File, Folder};

/// A folder that the page opens without a file of the user's: the examples, the programs of the RFCs.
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

impl Bundled {
    /// As the page would read it. The examples hold their mark, so that a copy that `Download` gives runs each on its bench
    /// in the desktop app (ide.md 10).
    pub fn folder(&self) -> Folder {
        let mut files: Vec<File> = self.files.iter().map(|file| File { path: file.path.to_owned(), bytes: file.bytes.to_vec() }).collect();
        if self.name == labcraft_ide::catalog::EXAMPLES_FOLDER {
            let (path, text) = labcraft_ide::catalog::EXAMPLES_MARK;
            files.push(File { path: path.to_owned(), bytes: text.as_bytes().to_vec() });
        }
        Folder { name: self.name.to_owned(), files, folders: Vec::new() }
    }
}

#[cfg(test)]
mod tests {
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    use serde_json::json;

    use super::*;
    use crate::host::Host;
    use crate::protocol::{Answer, ToWorker, decode, encode};

    /// Every function of each bundled folder, opened and drawn by the worker, and its drawing read back by the page:
    /// natively, and in WASM under Node, with the stack of a worker (`cargo xtask wasm`).
    #[test]
    fn every_bundled_function_is_drawn_and_crosses_to_the_page() {
        assert_eq!(BUNDLED.iter().map(|bundled| bundled.name).collect::<Vec<_>>(), ["examples", "docs/rfc"]);
        let mut drawn = 0usize;
        for bundled in BUNDLED {
            let mut host = Host::new(None);
            let open = ToWorker::Open {
                folder: std::sync::Arc::new(bundled.folder()),
                user_settings: String::new(),
                skipped: Vec::new(),
                show: None,
                detached: Vec::new(),
            };
            let answer: Answer = decode(&encode(&host.handle(open)).unwrap()).unwrap();
            assert!(answer.result.is_ok(), "{}: {:?}", bundled.name, answer.result);
            let listing = answer.listing.unwrap_or_else(|| panic!("{}: no listing", bundled.name));
            // `docs/rfc/count_to.lcf` is there to show the carry trap of #14, which spec 6.3 says gets `LC4107`: that warning
            // alone is let through, and must be there.
            let trap = |problem: &&crate::protocol::Problem| problem.code == "LC4107" && problem.file == "count_to.lcf";
            let shown: Vec<_> = listing.problems.iter().filter(|problem| !trap(problem)).collect();
            assert_eq!((listing.errors, shown.as_slice()), (0, [].as_slice()), "{}", bundled.name);
            let traps = listing.problems.iter().filter(trap).count();
            assert_eq!(traps, usize::from(bundled.name == "docs/rfc"), "{}: the trap of `count_to.lcf`", bundled.name);
            let functions: Vec<String> = listing.functions.iter().map(|listed| listed.function.clone()).collect();
            assert!(!functions.is_empty(), "{}", bundled.name);
            for function in functions {
                let params = json!({ "function": function }).to_string();
                let message = ToWorker::Command { request: 1, id: "view.show_function".to_owned(), params };
                let answer: Answer = decode(&encode(&host.handle(message)).unwrap()).unwrap();
                assert!(answer.result.is_ok(), "{}: {function}: {:?}", bundled.name, answer.result);
                let drawing = answer
                    .drawings
                    .into_iter()
                    .next()
                    .map(|(_, drawing)| drawing)
                    .unwrap_or_else(|| panic!("{}: {function}: no drawing", bundled.name));
                assert!(!drawing.groups.is_empty(), "{}: {function}", bundled.name);
                drawn += 1;
            }
        }
        assert!(drawn > 15, "{drawn} functions");
    }

    /// The page opens without an address on a function that the bundled folders have.
    #[test]
    fn the_page_opens_on_a_bundled_function() {
        use crate::link::{DEFAULT_FOLDER, DEFAULT_FUNCTION};
        let bundled = BUNDLED.iter().find(|bundled| bundled.name == DEFAULT_FOLDER).unwrap();
        let open = ToWorker::Open {
            folder: std::sync::Arc::new(bundled.folder()),
            user_settings: String::new(),
            skipped: Vec::new(),
            show: Some(DEFAULT_FUNCTION.to_owned()),
            detached: Vec::new(),
        };
        let answer = Host::new(None).handle(open);
        assert_eq!(answer.seen.main.function.as_deref(), Some(DEFAULT_FUNCTION));
        assert_eq!(answer.drawings.first().map(|(_, drawing)| drawing.function.clone()).as_deref(), Some(DEFAULT_FUNCTION));
    }
}
