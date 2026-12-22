//! A default value in text, as a file writes it after the `=` of a parameter (spec 4, R-21): read by the grammar for
//! `signature.add` and `signature.set_default`, and for the window, what a default typed after the name of a new input
//! is before the project judges it (notation 2.6, #827).

use labcraft_format::{read, write_unit};
use labcraft_graph::{Constant, Decl, NumeralKind, Operand};
use labcraft_types::{Interner, Limits, Name, Unit};

/// What follows the `=` of `fn f(x: any = text)`, as the grammar reads it; `Err` with the message of the parser when it
/// does not read, `Ok(None)` when it reads as something else than one default.
pub(crate) fn param_default(text: &str, names: &mut Interner, limits: &Limits) -> Result<Option<Constant>, String> {
    let wrapped = format!("labcraft 1\n\nfn f(x: any = {text}) -> () {{\n}}\n");
    let reading = read(wrapped.as_bytes(), names, limits);
    let Some(file) = reading.file else {
        return Err(reading.report.diagnostics().first().map(|diagnostic| diagnostic.message.clone()).unwrap_or_default());
    };
    let Decl::Function(function) = file.decl else { return Ok(None) };
    let [param] = function.signature.params.as_slice() else { return Ok(None) };
    Ok(param.default.clone())
}

/// What a default typed after the name of a new input reads as (notation 2.6, #827), before the project judges it: the
/// list of types opens on the type of a literal, and a text that reads as no constant is written between quotes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DefaultReading {
    /// A literal, or an array of them, with the type it has where nothing is expected (spec 3.4): `3` is an `i32`, `0.5`
    /// an `f64`, `0.5 A` an `f64[A]`, `"log"` a `string`, `none` an `error`; a number in a unit of time is a `duration`,
    /// which the list offers for it (`200 ms`). None when it does not tell it, for `check` to judge: `[]`, `[1, 2.5]`,
    /// `2 Volt` (a unit that is none).
    Literal(Option<String>),
    /// A path or a bare name, as written: a variant (`Mode.Fast`), a function (`core.lt`), or a name of nothing
    /// (`soak.log`), which only the project tells apart.
    Path(String),
    /// A variant with its values or a struct (`Reading.Value(0 V)`, `Limits { low: 220 V }`): the type that it names, as
    /// written (`Reading`, `Limits`).
    Construction(String),
    /// A text that opens like a number, a digit after a sign or none, and reads as no constant: `0,5 A`, `1.`,
    /// `192.168.1.5`. A number mistyped, never a text: kept as typed, for `signature.add` to refuse (notation 2.6, #827;
    /// decision of the owner, 2026-12-22).
    Mistyped,
    /// No constant of the language: `ASRL3::INSTR`, a hole, a call of a function.
    Nothing,
}

/// Whether `text` opens like a number: a digit, after a sign or none. One that reads as no constant is a number mistyped,
/// never a text (notation 2.6, #827).
pub(crate) fn opens_like_a_number(text: &str) -> bool {
    let trimmed = text.trim_start();
    trimmed.strip_prefix(['-', '+']).unwrap_or(trimmed).starts_with(|first: char| first.is_ascii_digit())
}

/// What `text`, typed as the default of a new input, reads as (notation 2.6, #827).
pub fn default_reading(text: &str, limits: &Limits) -> DefaultReading {
    let trimmed = text.trim();
    if trimmed.is_empty() || trimmed.contains(['\n', '\r']) {
        return DefaultReading::Nothing;
    }
    let mut names = Interner::new();
    let Ok(Some(constant)) = param_default(trimmed, &mut names, limits) else {
        return if opens_like_a_number(trimmed) { DefaultReading::Mistyped } else { DefaultReading::Nothing };
    };
    match &constant {
        Constant::Operand(Operand::Path(path)) => DefaultReading::Path(written(path.segments(), &names)),
        Constant::Operand(Operand::Bracket(..) | Operand::Hole(_)) => DefaultReading::Nothing,
        Constant::Operand(operand) => DefaultReading::Literal(literal_type(operand, &names, limits)),
        // A variant names its type before its own name; a call of a function, a bare name, is no constant (R-21).
        Constant::Call(call) if !call.callee.rest.is_empty() => {
            DefaultReading::Construction(written(call.callee.segments().take(call.callee.rest.len()), &names))
        }
        Constant::Call(_) => DefaultReading::Nothing,
        Constant::Struct(construction) => DefaultReading::Construction(written(construction.path.segments(), &names)),
    }
}

/// The segments of a path, as a file writes them.
fn written(segments: impl Iterator<Item = Name>, names: &Interner) -> String {
    segments.map(|name| names.resolve(name)).collect::<Vec<_>>().join(".")
}

/// The type of a literal where nothing is expected (spec 3.4), with a unit of time a `duration` and an integer that an
/// `i32` does not hold an `i64` (notation 2.6); none for one whose type it does not tell, kept as typed for `check` to
/// judge: `[]`, `[1, 2.5]`, a unit that is none, a variant in an array.
fn literal_type(operand: &Operand, names: &Interner, limits: &Limits) -> Option<String> {
    match operand {
        Operand::Number(_, numeral, None) => match numeral.kind {
            NumeralKind::Int(digits) => match labcraft_types::integer::value(numeral.negative, names.resolve(digits)) {
                Some(value) if i32::try_from(value).is_ok() => Some("i32".to_owned()),
                Some(value) if i64::try_from(value).is_ok() => Some("i64".to_owned()),
                _ => None,
            },
            NumeralKind::Float(_) | NumeralKind::Inf | NumeralKind::Nan => Some("f64".to_owned()),
        },
        Operand::Number(_, _, Some(unit)) => match labcraft_check::unit_of(unit, names) {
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

#[cfg(test)]
mod tests {
    use super::{DefaultReading, default_reading};
    use labcraft_types::Limits;

    fn reads(text: &str) -> DefaultReading {
        default_reading(text, &Limits::default())
    }

    fn literal(ty: &str) -> DefaultReading {
        DefaultReading::Literal(Some(ty.to_owned()))
    }

    #[test]
    fn a_literal_reads_with_the_type_it_has_where_nothing_is_expected() {
        assert_eq!(reads("0.5 A"), literal("f64[A]"));
        assert_eq!(reads("3"), literal("i32"));
        assert_eq!(reads("-3"), literal("i32"));
        assert_eq!(reads("0x00FF"), literal("i32"));
        assert_eq!(reads("1.5"), literal("f64"));
        assert_eq!(reads("true"), literal("bool"));
        assert_eq!(reads("none"), literal("error"));
        assert_eq!(reads("\"soak.log\""), literal("string"));
        assert_eq!(reads("2.5 mV"), literal("f64[mV]"));
        assert_eq!(reads("[1, 2, 5]"), literal("[i32]"));
        assert_eq!(reads("[]"), DefaultReading::Literal(None));
        // Beyond an `i32`, an `i64`; beyond it, no type (spec 3.1, 3.4).
        assert_eq!(reads("-2147483648"), literal("i32"));
        assert_eq!(reads("3000000000"), literal("i64"));
        assert_eq!(reads("10000000000000000000"), DefaultReading::Literal(None));
        // Kept as typed, its type left to `check`: elements of several types, a unit that is none (`LC2008`).
        assert_eq!(reads("[1, 2.5]"), DefaultReading::Literal(None));
        assert_eq!(reads("[1 V, 200 mV]"), DefaultReading::Literal(None));
        assert_eq!(reads("[Mode.Fast]"), DefaultReading::Literal(None));
        assert_eq!(reads("0.5 ohm"), DefaultReading::Literal(None));
        assert_eq!(reads("2 foo"), DefaultReading::Literal(None));
    }

    #[test]
    fn a_number_in_a_unit_of_time_is_a_duration() {
        assert_eq!(reads("200 ms"), literal("duration"));
        assert_eq!(reads("5 s"), literal("duration"));
        assert_eq!(reads("2 min"), literal("duration"));
        assert_eq!(reads("50 Hz"), literal("f64[Hz]"));
    }

    #[test]
    fn a_name_reads_as_written_for_the_project_to_tell() {
        assert_eq!(reads("Mode.Fast"), DefaultReading::Path("Mode.Fast".to_owned()));
        assert_eq!(reads("core.lt"), DefaultReading::Path("core.lt".to_owned()));
        assert_eq!(reads(" soak.log "), DefaultReading::Path("soak.log".to_owned()));
        assert_eq!(reads("soak_bench"), DefaultReading::Path("soak_bench".to_owned()));
        assert_eq!(reads("Reading.Value(0 V)"), DefaultReading::Construction("Reading".to_owned()));
        assert_eq!(reads("Limits { low: 220 V, high: 240 V }"), DefaultReading::Construction("Limits".to_owned()));
    }

    #[test]
    fn what_reads_as_no_constant_is_nothing() {
        assert_eq!(reads("ASRL3::INSTR"), DefaultReading::Nothing);
        assert_eq!(reads("?"), DefaultReading::Nothing);
        assert_eq!(reads("g(1)"), DefaultReading::Nothing);
        assert_eq!(reads(""), DefaultReading::Nothing);
        assert_eq!(reads("a\nb"), DefaultReading::Nothing);
        assert_eq!(reads("soak log"), DefaultReading::Nothing);
        assert_eq!(reads("+x"), DefaultReading::Nothing);
    }

    /// A text that opens like a number and reads as no constant is a number mistyped, never a text (decision of the
    /// owner, 2026-12-22).
    #[test]
    fn what_opens_like_a_number_and_does_not_read_is_mistyped() {
        for typed in ["0,5 A", "1.", "192.168.1.5", "-0,5", " 3,3 V", "+1"] {
            assert_eq!(reads(typed), DefaultReading::Mistyped, "{typed}");
        }
    }
}
