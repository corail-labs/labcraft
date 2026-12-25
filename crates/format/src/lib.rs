//! L2: reading and writing the text format (`docs/architecture.md`, section 4). It takes bytes and
//! returns values: only the command line touches the file system.
//!
//! Diagnostics made here have an empty `file`, since this crate does not know where the bytes came
//! from. Each file has a `Report` of its own, which the caller names with `Report::set_file` before
//! merging it. A file that gets a code that stands alone (`docs/cli.md`, section 1) keeps that code
//! only, whatever warnings came before: `read` gives it a new report.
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

pub mod block;
mod canonicalize;
mod decode;
mod lexer;
mod order;
mod parser;
mod read;
mod write;

pub use canonicalize::{Formatted, canonicalize, coordinate_value, format, signed_coordinate};
pub use decode::decode;
pub use lexer::{Keyword, Lexer, NAMELESS, Token, TokenKind, fresh, is_fill, is_invisible, is_name, is_name_char, numbering_after};
pub use order::{BodyOrders, Unorderable, canonical_order, canonical_orders, waits_in_cycles};
pub use read::{OUTLINE_FIRST_LINE, Read, STACK_SIZE, read, read_outline, read_outline_mapped};
pub use write::{TooLarge, write, write_constant, write_declaration, write_line, write_operand, write_pattern, write_type, write_unit};
