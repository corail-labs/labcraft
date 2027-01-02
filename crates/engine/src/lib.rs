//! L6: the session and the registry of commands (`docs/architecture.md`, 10.8; `docs/commands.md`). Everything LabCraft
//! does is a command (D-18): the command line, the MCP server and the viewer call [`Session::execute`] with an id and
//! JSON parameters. The files of a project are reached through the [`Workspace`] that the app gives: only an app
//! touches the file system.
//!
//! `labcraft-cli check` and `fmt` take folders and files anywhere on the disk, named from the current folder, which a
//! command does not (`docs/commands.md`, section 2): they call [`folders::check_folders`] and [`fmt::format_paths`],
//! the code behind `library.check` and `file.format`.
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

mod bound;
pub mod bug_report;
mod catalog;
pub mod consent;
pub mod drawings;
mod edits;
pub mod error;
mod external;
mod files;
pub mod fmt;
pub mod folders;
mod functions;
pub mod gesture;
pub mod guide;
pub mod history;
pub mod journal;
mod kept;
pub mod linked;
pub mod panics;
mod params;
pub mod paths;
mod project;
pub mod refusal;
pub mod registry;
pub mod runs;
pub mod session;
pub mod settings;
pub mod shipped;
mod simulations;
pub mod text;
pub mod view;
pub mod walk;
pub mod workspace;

pub use edits::{new_library_refused, new_type_refused, places, revision};
pub use error::CommandError;
pub use gesture::Gesture;
pub use history::Author;
pub use labcraft_check::manifest::shown as manifest_of;
pub use labcraft_check::{kept_by, lost_by};
pub use project::NEW_MAIN;
pub use runs::{Clock, JsonProblem, Patient, Runs, Still, Waiter, read_json, run_to_end};
pub use session::{Config, Session, refuse_to_agents};
pub use shipped::{Shipped, ShippedFile, ShippedLibrary};
pub use workspace::{Memory, ReadOnly, Workspace};

#[cfg(test)]
mod tests;
