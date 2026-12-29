//! The command line (`docs/cli.md`), as a library too: the viewer (`apps/labcraft`) takes from it the disk as a
//! workspace (`disk`), the libraries shipped (`shipped`), the text of a report (`output`) and its options (`args`).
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

pub mod args;
pub mod attach;
pub mod check;
pub mod clock;
pub mod diagram;
pub mod disk;
pub mod elsewhere;
pub mod exec;
pub mod fmt;
pub mod machine;
pub mod mcp;
pub mod output;
pub mod run;
pub mod setup;
pub mod user_settings;
pub mod walk;

/// Every library shipped with LabCraft, as `engine` takes them (`labcraft-libs`, which no crate of `crates/` sees).
pub use labcraft_libs::shipped;
/// Every native library shipped with LabCraft, for a session that runs programs: `run`, `mcp` and the desktop IDE.
pub use labcraft_libs::{Console, Sink, natives, natives_with};
