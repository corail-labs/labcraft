//! L0: what everything needs, with no knowledge of files (`docs/architecture.md`, section 2).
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

mod code;
pub mod integer;
mod limits;
pub mod listing;
mod name;
pub mod panel;
pub mod printed;
mod report;
pub mod text;
mod ty;
mod unit;
mod wire_name;

pub use code::{Code, Severity};
pub use limits::{Limits, MAX_FILE_SIZE, MAX_NESTING};
pub use name::{Frozen, Interner, Name, normalize};
pub use printed::error_text;
pub use report::{
    CheckCounts, CheckDocument, CheckSummary, Diagnostic, Edit, FileCounts, FileEntry, FileResult, Fix, FmtDocument, FmtSummary, MAX_LIST, MAX_TEXT,
    Node, Position, Related, Report, Span, Status, Wire, cut_text, is_cut,
};
pub use ty::{Bound, Fit, FitKey, FnParam, LibraryId, MAX_ARRAY_DIMENSIONS, NumberKind, Ty, TyId, TypeOutOfBounds, TypeTable, Variant};
pub use unit::{AmbiguousUnit, Unit, UnitError, parse_unit, typed_quantity, unit_names};
pub use wire_name::WireName;
