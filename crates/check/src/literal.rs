//! The type of a literal where nothing is expected (spec 3.4): what the window shows before the project judges it, for the
//! default of a new input (notation 2.6, #827) and for a carry that would lose its written type (#829).

use labcraft_format::write_unit;
use labcraft_graph::{NumeralKind, Operand};
use labcraft_types::{Interner, Limits, Unit};

/// Why a carry keeps the type it writes (#829): without it, it would take `start`, the type of its initial value, not
/// `written`. One text for `structure.set_carry_type`, which refuses, and the window, which greys "No type".
pub fn carry_keeps_its_type(start: &str, carry: &str, written: &str) -> String {
    format!("Its initial value has the type `{start}`: without its written type the carry `{carry}` would have it, not `{written}`")
}

/// Why a carry cannot give way to its initial value ("Make it a notch", #808).
#[derive(Clone, Copy, Debug)]
pub enum NoNotch<'a> {
    /// It starts from a hole.
    Hole,
    /// It starts from a constant and writes its type.
    Typed,
    /// A reader of it stands where a body of the loop binds another value of this name, that of its initial value (R-3).
    Hidden(&'a str),
}

/// One text for `structure.inline_carry`, which refuses, and the window, which greys "Make it a notch" (#832).
pub fn carry_is_no_notch(carry: &str, why: NoNotch<'_>) -> String {
    match why {
        NoNotch::Hole => format!("The carry `{carry}` starts from a hole: there is no outer value to read"),
        NoNotch::Typed => {
            format!("The carry `{carry}` writes its type, which a named constant cannot keep: its readers could read another type")
        }
        NoNotch::Hidden(outer) => {
            format!("A reader of the carry `{carry}` stands where the body binds another `{outer}` (R-3): it would read that one")
        }
    }
}

/// The type of a literal where nothing is expected (spec 3.4), with a unit of time a `duration` and an integer that an
/// `i32` does not hold an `i64` (notation 2.6); none for one whose type it does not tell, kept as typed for `check` to
/// judge: `[]`, `[1, 2.5]`, a unit that is none, a variant in an array.
pub fn literal_type(operand: &Operand, names: &Interner, limits: &Limits) -> Option<String> {
    match operand {
        Operand::Number(_, numeral, None) => match numeral.kind {
            NumeralKind::Int(digits) => match labcraft_types::integer::value(numeral.negative, names.resolve(digits)) {
                Some(value) if i32::try_from(value).is_ok() => Some("i32".to_owned()),
                Some(value) if i64::try_from(value).is_ok() => Some("i64".to_owned()),
                _ => None,
            },
            NumeralKind::Float(_) | NumeralKind::Inf | NumeralKind::Nan => Some("f64".to_owned()),
        },
        Operand::Number(_, _, Some(unit)) => match crate::unit_of(unit, names) {
            Ok(meant) if meant.same_dimension(&Unit::SECOND) => Some("duration".to_owned()),
            Ok(_) => Some(format!("f64[{}]", write_unit(unit, names, usize::try_from(limits.max_file_size).unwrap_or(usize::MAX)))),
            Err(_) => None,
        },
        Operand::Text(..) => Some("string".to_owned()),
        Operand::Bool(..) => Some("bool".to_owned()),
        Operand::None(_) => Some("error".to_owned()),
        // Elements of one type tell it; of several, which one decides is for `check` (spec 3.4).
        Operand::Array(_, values) => {
            let types: Vec<Option<String>> = values.iter().map(|value| literal_type(value, names, limits)).collect();
            match types.first() {
                Some(Some(first)) if types.iter().all(|ty| ty.as_ref() == Some(first)) => Some(format!("[{first}]")),
                _ => None,
            }
        }
        Operand::Path(_) | Operand::Bracket(..) | Operand::Hole(_) => None,
    }
}
