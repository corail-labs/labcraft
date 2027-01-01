//! `kit-shell`: the shell of the window of an IDE, for any IDE (`docs/ide.md`, section 11): the top bar, the bars of icons, the
//! toolbar of a tab, the panel of something to come, a panel at the foot of another, a text to read, a card, the start page, the command palette
//! and its JSON form, the inspector as a list of fields, the text fields behind a dialog, the settings view, the status bar,
//! the window of one document, a dialog and its window, the kinds of file that open in a tab and their views. On egui; the
//! docking and the detached windows come from `craft-ui`, the menus from `craft-menu`.
//!
//! It depends on no crate of LabCraft (`cargo xtask layers`): it knows no command, no file and no language. The host
//! gives what to show, as data, and turns what comes back into its own commands. Offered to `craft-libs` once stable.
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

pub mod behind;
pub mod card;
pub mod dialog;
pub mod dialog_window;
pub mod document;
pub mod foot;
pub mod frame;
pub mod fuzzy;
pub mod icon;
pub mod icon_bar;
pub mod inspector;
pub mod key;
pub mod kinds;
pub mod lines;
pub mod palette;
pub mod panel_header;
pub mod planned;
pub mod prose;
pub mod settings;
pub mod start;
pub mod status;
pub mod theme;
pub mod toolbar;
pub mod top_bar;
pub mod words;
