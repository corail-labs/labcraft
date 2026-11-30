//! What the tests of the viewer share: a folder of their own, and two programs; and those of the agents, their window
//! ([`agents`]).
#![allow(dead_code, reason = "each test file uses its part")]

pub mod agents;

use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder of its own under the temporary folder, removed at the end.
pub struct Folder(pub PathBuf);

impl Folder {
    pub fn new(files: &[(&str, &str)]) -> Folder {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let path = std::env::temp_dir().join(format!("labcraft-viewer-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        std::fs::create_dir_all(&path).unwrap();
        for (name, text) in files {
            std::fs::write(path.join(name), text).unwrap();
        }
        Folder(path.canonicalize().unwrap())
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub const ONE: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    y = core.add(x, 1.0)\n}\n";
pub const TWO: &str = "labcraft 1\n\nuse core\n\nfn main(x: f64) -> (y: f64) {\n    a = core.mul(x, 2.0)\n    y = core.add(a, 1.0)\n}\n";

/// The test-group `clock` of `.config/nextest.toml`, which runs last and alone, names `test` of this binary, or the whole
/// binary for `None`: renamed or moved, a test that bounds a duration from above would run beside the others again
/// without a word from nextest (#420). The name comes with the function, so that renaming it does not build.
pub fn in_the_clock_group(test: Option<(&str, fn())>) {
    let config = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.config/nextest.toml")).unwrap();
    let binary = format!("package({}) & binary({})", env!("CARGO_PKG_NAME"), env!("CARGO_CRATE_NAME"));
    let clause = match test {
        Some((name, _)) => format!("({binary} & test(={name}))"),
        None => format!("({binary})"),
    };
    assert!(config.contains("clock = { max-threads = 1 }"), "`.config/nextest.toml` has no group `clock` of one thread");
    let group = config.split("[[profile.default.overrides]]").find(|block| block.contains("test-group = 'clock'"));
    assert!(group.is_some_and(|block| block.contains(&clause)), "the group `clock` of `.config/nextest.toml` has no `{clause}`");
}
