//! The inputs and outputs of an entry of `functions.list` (`docs/commands.md`, 6.1), as data: what the engine writes and
//! a client reads, so that no client reads the signature text again to find its types.

use serde::{Deserialize, Serialize};

use crate::{FitKey, MAX_NESTING, NumberKind, Unit, parse_unit};

/// What the rule of fit (spec 3.3, 3.4) judges a type by, in a form that holds outside a type table.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SlotFit {
    /// A number: its kind as the language writes it (`f64`), and its unit, absent when it has none (`V`, `m/s^2`).
    Number {
        number: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        unit: Option<String>,
    },
    /// A type of no parts other than a number: `bool`, `string`, `bytes`, `timestamp`, `duration`, `error`.
    Base { base: String },
    /// A type variable of the signature, with its bound (`Number`), which takes any type its bound allows.
    Variable {
        variable: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        bound: Option<String>,
    },
    /// A number that the call works out from the type variables or the parameters it names: `A·B`, `√N`, `f64[unit]`.
    Numbers { numbers: Vec<String> },
    /// An array of a type variable (`[T]`, `[[T]]`, `[T; 2]`): any array of its element, with its number of dimensions
    /// when it is written.
    Array {
        array: Box<SlotFit>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dimensions: Option<u32>,
    },
    /// Any other type, by its text, an alias followed to what it names: two such types match when their texts are equal,
    /// a `…` matching any part (`fn(…) -> (…)` takes any function), and each of `variables`, the type variables of the
    /// signature that the text writes (`T` in `queue<T>`), standing for any type ([`has_shape`]).
    Shape {
        shape: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        variables: Vec<String>,
    },
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// An input, an output, a field of a struct or a value of a variant.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Slot {
    /// Empty for a value of a variant, which has none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// As the language writes it, as the signature does.
    #[serde(rename = "type", default)]
    pub ty: String,
    /// What the rule of fit reads; absent for an input that takes only a literal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fit: Option<SlotFit>,
    /// An input with no default, and not variadic: a call wires it or fills it.
    #[serde(default, skip_serializing_if = "is_false")]
    pub required: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub variadic: bool,
    /// An input wired by its name only: one with a default after a variadic one (spec 5.4, R-11).
    #[serde(default, skip_serializing_if = "is_false")]
    pub named_only: bool,
    /// An input that takes only text written in the call, never a wire: a `kind` (spec A.1), the template of
    /// `string.format` (5.4).
    #[serde(default, skip_serializing_if = "is_false")]
    pub literal: bool,
    /// The description of an input or an output (spec 4), its lines joined; only when `docs` asks for it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub doc: String,
}

/// A variant of an enum, with its values.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariantSlots {
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<Slot>,
}

/// The parts of an entry that hold types: those of a function, or those of a type (a struct, an enum, an alias). An
/// opaque type has none.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Typed {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<Slot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<Slot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Slot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<VariantSlots>,
    /// What an alias names.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is: Option<Slot>,
    /// The parts are cut: what is left out would have made the entry too large.
    #[serde(default, skip_serializing_if = "is_false")]
    pub truncated: bool,
}

impl SlotFit {
    /// The fit of any other type, written `shape`, with those of the type variables `in_scope` that it writes.
    pub fn shape<'a>(shape: String, in_scope: impl IntoIterator<Item = &'a str>) -> SlotFit {
        let variables = in_scope.into_iter().filter(|variable| writes(&shape, variable)).map(str::to_owned).collect();
        SlotFit::Shape { shape, variables }
    }

    /// The fit of a type of no parts written as the language writes it (`f64`, `duration`), unit apart: None for any other.
    pub fn of_base(text: &str) -> Option<SlotFit> {
        if NumberKind::from_name(text).is_some() {
            return Some(SlotFit::Number { number: text.to_owned(), unit: None });
        }
        BASES.contains(&text).then(|| SlotFit::Base { base: text.to_owned() })
    }

    /// The key that [`FitKey::fit`] judges a number or a type of no parts by; None for any other, and for a unit the
    /// language does not read.
    pub fn key(&self) -> Option<FitKey> {
        match self {
            SlotFit::Number { number, unit } => {
                let unit = match unit {
                    None => Unit::ONE,
                    Some(unit) => parse_unit(unit, MAX_NESTING).ok()?,
                };
                Some(FitKey::Number(NumberKind::from_name(number)?, unit))
            }
            SlotFit::Base { base } => Some(match base.as_str() {
                "bool" => FitKey::Bool,
                "string" => FitKey::String,
                "bytes" => FitKey::Bytes,
                "timestamp" => FitKey::Timestamp,
                "duration" => FitKey::Duration,
                "error" => FitKey::Error,
                _ => return None,
            }),
            _ => None,
        }
    }
}

/// Whether the type written `text` has the form of `shape`, each of `variables` standing there for one type, the same at each
/// place: `queue<T>` takes `queue<f64[A]>`, and no `notifier<bool>` (spec 3.5).
pub fn has_shape(text: &str, shape: &str, variables: &[String]) -> bool {
    let mut bound: Vec<(&str, &str)> = Vec::new();
    let (mut text, mut shape) = (text, shape);
    // A name after a `.` is that of a type of a library, never a variable.
    let mut after_dot = false;
    loop {
        let (word, after) = shape.split_at(word_end(shape));
        if word.is_empty() {
            let (mut found, mut expected) = (text.chars(), shape.chars());
            match (found.next(), expected.next()) {
                (None, None) => return true,
                (Some(a), Some(b)) if a == b => after_dot = a == '.',
                _ => return false,
            }
            (text, shape) = (found.as_str(), expected.as_str());
            continue;
        }
        let variable = !after_dot && variables.iter().any(|variable| variable == word);
        let (part, rest) = text.split_at(if variable { type_end(text) } else { word_end(text) });
        let expected = if variable { bound.iter().find(|(name, _)| *name == word).map_or(part, |&(_, known)| known) } else { word };
        if part.is_empty() || part != expected {
            return false;
        }
        if variable {
            bound.push((word, part));
        }
        (text, shape, after_dot) = (rest, after, false);
    }
}

fn in_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Where the word that starts `text` ends.
fn word_end(text: &str) -> usize {
    text.find(|c: char| !in_word(c)).unwrap_or(text.len())
}

/// Where the type that starts `text` ends: at the `,`, the `;` or the bracket that closes what it is written in.
fn type_end(text: &str) -> usize {
    let mut depth = 0_usize;
    let mut before = ' ';
    for (at, c) in text.char_indices() {
        match c {
            // The arrow of a function type closes nothing.
            '>' if before == '-' => {}
            '<' | '(' | '[' | '{' => depth += 1,
            ',' | ';' if depth == 0 => return at,
            '>' | ')' | ']' | '}' => match depth.checked_sub(1) {
                Some(outside) => depth = outside,
                None => return at,
            },
            _ => {}
        }
        before = c;
    }
    text.len()
}

/// Whether `text` writes `name` as a word of its own, not after a `.`.
fn writes(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(at, _)| {
        let before = text.get(..at).and_then(|before| before.chars().next_back());
        let after = text.get(at + name.len()..).and_then(|after| after.chars().next());
        !before.is_some_and(|c| in_word(c) || c == '.') && !after.is_some_and(in_word)
    })
}

/// The types of no parts other than the numbers, as [`SlotFit::Base`] names them.
const BASES: [&str; 6] = ["bool", "string", "bytes", "timestamp", "duration", "error"];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_form_of_fit_reads_back() {
        let slot = Slot {
            name: "limit".to_owned(),
            ty: "f64[V]".to_owned(),
            fit: Some(SlotFit::Number { number: "f64".to_owned(), unit: Some("V".to_owned()) }),
            required: true,
            ..Slot::default()
        };
        let written = serde_json::to_value(&slot).unwrap_or_default();
        assert_eq!(written, serde_json::json!({ "name": "limit", "type": "f64[V]", "fit": { "number": "f64", "unit": "V" }, "required": true }));
        for fit in [
            serde_json::json!({ "base": "duration" }),
            serde_json::json!({ "variable": "N", "bound": "Number" }),
            serde_json::json!({ "numbers": ["A", "B"] }),
            serde_json::json!({ "array": { "variable": "T" }, "dimensions": 2 }),
            serde_json::json!({ "shape": "visa.Session" }),
            serde_json::json!({ "shape": "queue<T>", "variables": ["T"] }),
        ] {
            let read: Option<SlotFit> = serde_json::from_value(fit.clone()).ok();
            assert_eq!(read.and_then(|read| serde_json::to_value(read).ok()), Some(fit));
        }
    }

    /// Worked by hand from spec 3.5: a type variable binds a whole type, the same one at each place.
    #[test]
    fn a_shape_takes_the_types_of_its_form() {
        for (shape, text, takes) in [
            ("queue<T>", "queue<f64[A]>", true),
            ("queue<T>", "queue<[visa.Session; 2]>", true),
            ("queue<T>", "queue<fn(f64, bool) -> (f64)>", true),
            ("queue<T>", "queue<queue<bool>>", true),
            ("queue<T>", "notifier<bool>", false),
            ("queue<T>", "queue<>", false),
            ("queue<T>", "queue<bool", false),
            ("queue<T>", "f64", false),
            ("fn(T, queue<T>) -> (U)", "fn([bool], queue<[bool]>) -> (f64[V])", true),
            ("fn(T, queue<T>) -> (U)", "fn(bool, queue<string>) -> (bool)", false),
            // A type of a library named as the variable is no variable.
            ("queue<lab.T>", "queue<lab.T>", true),
            ("queue<lab.T>", "queue<lab.cell>", false),
            ("visa.Session", "visa.Session", true),
            ("visa.Session", "visa.Sessions", false),
        ] {
            assert_eq!(has_shape(text, shape, &["T".to_owned(), "U".to_owned()]), takes, "{shape} {text}");
        }
    }

    #[test]
    fn a_shape_names_the_variables_that_it_writes() {
        let variables = |text: &str| match SlotFit::shape(text.to_owned(), ["T", "U"]) {
            SlotFit::Shape { variables, .. } => variables,
            other => panic!("{other:?}"),
        };
        assert_eq!(variables("queue<T>"), ["T"]);
        assert_eq!(variables("fn(U) -> (T)"), ["T", "U"]);
        assert!(variables("queue<lab.T>").is_empty() && variables("notifier<Type>").is_empty());
    }
}
