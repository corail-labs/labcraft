//! What the view `Type` shows of a `.lct` (ide.md 3, #277): its kind, its documentation, and its members with their types
//! as the text writes them, the unit of a number apart; and the type of a field with another unit. The window asks it of
//! the text it reads, as the commands of a type read that text (`members.rs`): nothing of the language is parsed or
//! written above this crate.

use labcraft_format::{write_type, write_unit};
use labcraft_graph::{Attached, Decl, TypeExpr};
use labcraft_types::{Interner, Limits, NumberKind};

use crate::model::Edit;
use crate::{EditError, cut};

/// What a `.lct` declares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormKind {
    Struct,
    Enum,
    /// A type that names another one (`type Volts = f64[V]`).
    Alias,
    /// `opaque`, a type of a library that only its functions make.
    Opaque,
}

impl FormKind {
    /// The word the view `Type` heads it with.
    pub fn word(self) -> &'static str {
        match self {
            FormKind::Struct => "struct",
            FormKind::Enum => "enum",
            FormKind::Alias => "alias",
            FormKind::Opaque => "opaque",
        }
    }
}

/// A type as the view `Type` shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Form {
    pub name: String,
    pub kind: FormKind,
    /// Its documentation, its `///` lines without their marks, one per line.
    pub doc: String,
    /// The fields of a struct, or the variants of an enumeration, in their order.
    pub members: Vec<Member>,
    /// The type that an alias names, as the text writes it.
    pub alias: Option<String>,
}

/// A field or a variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub name: String,
    /// The type of a field, as the text writes it (`f64[V]`); empty for a variant.
    pub ty: String,
    /// That type without the unit of its number (`f64`, `[f64]`); the type itself when it has no number.
    pub base: String,
    /// The unit of its number, as the text writes it (`V`); none without a unit.
    pub unit: Option<String>,
    /// Its type is a number, or an array of numbers: it takes a unit.
    pub takes_unit: bool,
    /// The types of the values that a variant holds, as the text writes them.
    pub values: Vec<String>,
}

/// The type that the `.lct` at `path` declares, as the view `Type` shows it. A text that does not parse, or that declares no
/// type, is refused as the commands of a type refuse it.
pub fn type_form(path: &str, text: &str, limits: &Limits) -> Result<Form, EditError> {
    let edit = Edit::read_type_or(path, text, limits, "its form cannot be shown")?;
    let Decl::Type(declared) = &edit.file.decl else { return Err(EditError::internal("the file lost its type")) };
    let limit = whole(limits);
    let written = |ty: &TypeExpr| write_type(ty, &edit.names, limit);
    let (kind, members, alias) = match &declared.ty {
        TypeExpr::Struct(structure) => {
            let fields = structure.fields.iter().map(|field| {
                let (base, unit, takes_unit) = split_unit(&field.ty, &edit.names, limit);
                Member { name: edit.text(field.name).to_owned(), ty: written(&field.ty), base, unit, takes_unit, values: Vec::new() }
            });
            (FormKind::Struct, fields.collect(), None)
        }
        TypeExpr::Enum(enumeration) => {
            let variants = enumeration.variants.iter().map(|variant| Member {
                name: edit.text(variant.name).to_owned(),
                ty: String::new(),
                base: String::new(),
                unit: None,
                takes_unit: false,
                values: variant.payload.iter().map(written).collect(),
            });
            (FormKind::Enum, variants.collect(), None)
        }
        TypeExpr::Named(named) if named.path.rest.is_empty() && named.args.is_empty() && edit.text(named.path.first) == "opaque" => {
            (FormKind::Opaque, Vec::new(), None)
        }
        other => (FormKind::Alias, Vec::new(), Some(written(other))),
    };
    Ok(Form { name: edit.text(declared.name).to_owned(), kind, doc: doc_of(&declared.comments), members, alias })
}

/// `ty`, a type as a file writes it (`f64[V]`, `[f64]`), with its number given `unit`, or without a unit for none: the type
/// that "Unit" of the view `Type` sends to `type.set_member`. A type with no number, or a unit that is not one, is
/// `params.invalid`.
pub fn with_unit(ty: &str, unit: Option<&str>, limits: &Limits) -> Result<String, EditError> {
    let mut names = Interner::new();
    let refused = |why: String| EditError::invalid("unit", why);
    let mut ty = alone(ty, &mut names, limits).ok_or_else(|| refused(format!("`{}` is not one type of the language (spec 3.2)", cut(ty))))?;
    let unit = match unit.map(str::trim).filter(|unit| !unit.is_empty()) {
        None => None,
        Some(text) => {
            let read = alone(&format!("f64[{text}]"), &mut names, limits);
            let unit = read.and_then(|ty| match ty {
                TypeExpr::Named(named) => named.unit,
                _ => None,
            });
            Some(unit.ok_or_else(|| refused(format!("`{}` is not a unit (spec 3.3)", cut(text))))?)
        }
    };
    let Some(number) = number_mut(&mut ty, &names) else {
        return Err(refused("the type has no number: only a number, or an array of numbers, takes a unit (spec 3.3)".to_owned()));
    };
    *number = unit;
    Ok(write_type(&ty, &names, whole(limits)))
}

/// `ty`, a new type picked for a field, given the field's `unit` when its number has none: "Type" of the view `Type`
/// changes the type, and "Unit", a column of its own, stays (`f32` for `f64[V]` gives `f32[V]`). A type that has a unit
/// of its own, that has no number, or that does not read, is `ty` as it is.
pub fn keep_unit(ty: &str, unit: Option<&str>, limits: &Limits) -> String {
    let mut names = Interner::new();
    let unitless = alone(ty, &mut names, limits).is_some_and(|mut read| number_mut(&mut read, &names).is_some_and(|number| number.is_none()));
    match unit {
        Some(unit) if unitless => with_unit(ty, Some(unit), limits).unwrap_or_else(|_| ty.to_owned()),
        _ => ty.to_owned(),
    }
}

/// The unit of `ty`, a type as the check writes it, when it is a number with a unit (`V` for `f64[V]`), as `node.set_unit`
/// takes it, without its brackets: what a wire on `x` of a `core.unitless` gives it (#833). None for a number without one,
/// an array, another type, or a text that is no type.
pub(crate) fn unit_of_number(ty: &str, limits: &Limits) -> Option<String> {
    let mut names = Interner::new();
    let mut ty = alone(ty, &mut names, limits).filter(|ty| matches!(ty, TypeExpr::Named(_)))?;
    let unit = number_mut(&mut ty, &names)?.take()?;
    Some(write_unit(&unit, &names, whole(limits)))
}

/// A bound past which no text of a type is cut: that of a file.
fn whole(limits: &Limits) -> usize {
    usize::try_from(limits.max_file_size).unwrap_or(usize::MAX)
}

/// The type of `text` alone, as the declaration of an alias reads it; none when it is not one type.
fn alone(text: &str, names: &mut Interner, limits: &Limits) -> Option<TypeExpr> {
    crate::members::one_type(text, ("", ""), names, limits).ok()
}

/// The unit of the number of `ty`, its own or that of the elements of its arrays.
fn number_mut<'t>(ty: &'t mut TypeExpr, names: &Interner) -> Option<&'t mut Option<labcraft_graph::UnitExpr>> {
    match ty {
        TypeExpr::Named(named)
            if named.path.rest.is_empty() && named.args.is_empty() && NumberKind::from_name(names.resolve(named.path.first)).is_some() =>
        {
            Some(&mut named.unit)
        }
        TypeExpr::Array(array) => number_mut(&mut array.element, names),
        _ => None,
    }
}

/// `ty` written without the unit of its number, that unit, and whether it has a number.
fn split_unit(ty: &TypeExpr, names: &Interner, limit: usize) -> (String, Option<String>, bool) {
    let mut bare = ty.clone();
    match number_mut(&mut bare, names) {
        Some(unit) => {
            let written = unit.take().map(|unit| write_unit(&unit, names, limit));
            (write_type(&bare, names, limit), written, true)
        }
        None => (write_type(ty, names, limit), None, false),
    }
}

/// The documentation of a declaration: its `///` lines, without the marks, one per line, whole.
fn doc_of(comments: &Attached) -> String {
    crate::doc_of(comments).join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const STEP: &str = "labcraft 1\n\n/// A test step.\n/// Two lines.\ntype Step = struct {\n    name: string, // as the report shows it\n    low: f64[mV],\n    points: [f64[V]],\n    ratio: f64,\n}\n";

    fn member(name: &str, ty: &str, base: &str, unit: Option<&str>, takes_unit: bool) -> Member {
        Member { name: name.to_owned(), ty: ty.to_owned(), base: base.to_owned(), unit: unit.map(str::to_owned), takes_unit, values: Vec::new() }
    }

    /// The form of a struct, written by hand from the text above: each field, its type, and the unit of its number apart.
    #[test]
    fn a_struct_gives_its_fields_with_the_unit_apart() {
        let form = type_form("Step.lct", STEP, &Limits::default()).unwrap();
        assert_eq!((form.name.as_str(), form.kind, form.doc.as_str(), form.alias), ("Step", FormKind::Struct, "A test step.\nTwo lines.", None));
        assert_eq!(
            form.members,
            [
                member("name", "string", "string", None, false),
                member("low", "f64[mV]", "f64", Some("mV"), true),
                member("points", "[f64[V]]", "[f64]", Some("V"), true),
                member("ratio", "f64", "f64", None, true),
            ]
        );
    }

    #[test]
    fn an_enumeration_gives_its_variants_and_the_types_of_their_values() {
        let text = "labcraft 1\n\ntype Reading = enum {\n    Value(f64[V], string),\n    Missing,\n}\n";
        let form = type_form("Reading.lct", text, &Limits::default()).unwrap();
        assert_eq!((form.kind, form.doc.as_str()), (FormKind::Enum, ""));
        let variants: Vec<(&str, Vec<&str>)> =
            form.members.iter().map(|m| (m.name.as_str(), m.values.iter().map(String::as_str).collect())).collect();
        assert_eq!(variants, [("Value", vec!["f64[V]", "string"]), ("Missing", vec![])]);
    }

    #[test]
    fn an_alias_and_an_opaque_type_have_no_member() {
        let form = type_form("Volts.lct", "labcraft 1\n\ntype Volts = f64[V]\n", &Limits::default()).unwrap();
        assert_eq!((form.kind, form.alias.as_deref(), form.members.len()), (FormKind::Alias, Some("f64[V]"), 0));
        let form = type_form("Handle.lct", "labcraft 1\n\ntype Handle = opaque\n", &Limits::default()).unwrap();
        assert_eq!((form.kind, form.alias), (FormKind::Opaque, None));
    }

    #[test]
    fn a_text_that_does_not_parse_has_no_form() {
        let refused = type_form("Bad.lct", "labcraft 1\n\ntype Bad =\n", &Limits::default()).unwrap_err();
        assert_eq!(refused.code, "file.unparsed");
    }

    /// The documentation is whole: the view writes it back as it shows it, and a line cut would lose its end.
    #[test]
    fn a_long_line_of_documentation_is_whole() {
        let line = "a".repeat(300);
        let text = format!("labcraft 1\n\n/// {line}\ntype Volts = f64[V]\n");
        assert_eq!(type_form("Volts.lct", &text, &Limits::default()).unwrap().doc, line);
    }

    /// The unit given to a number, to the number of an array, taken away; refused where there is no number or no unit.
    #[test]
    fn with_unit_gives_the_number_its_unit() {
        let limits = Limits::default();
        assert_eq!(with_unit("f64", Some("V"), &limits).unwrap(), "f64[V]");
        assert_eq!(with_unit("f64[V]", Some("mA"), &limits).unwrap(), "f64[mA]");
        assert_eq!(with_unit("[f64[V]]", Some("kΩ"), &limits).unwrap(), "[f64[kΩ]]");
        assert_eq!(with_unit("i32[V]", None, &limits).unwrap(), "i32");
        assert_eq!(with_unit("f64", Some("m/s"), &limits).unwrap(), "f64[m/s]");
        assert_eq!(with_unit("string", Some("V"), &limits).unwrap_err().code, "params.invalid");
        assert_eq!(with_unit("f64", Some("V]"), &limits).unwrap_err().code, "params.invalid");
    }

    /// A type picked for a field keeps the unit of the field when it has none of its own (`f32` for `f64[V]`); a type with
    /// a unit, or with no number, is taken as it is.
    #[test]
    fn a_new_type_keeps_the_unit_of_its_field() {
        let limits = Limits::default();
        assert_eq!(keep_unit("f32", Some("V"), &limits), "f32[V]");
        assert_eq!(keep_unit("[i32]", Some("mA"), &limits), "[i32[mA]]");
        assert_eq!(keep_unit("f64[mV]", Some("V"), &limits), "f64[mV]");
        assert_eq!(keep_unit("string", Some("V"), &limits), "string");
        assert_eq!(keep_unit("f32", None, &limits), "f32");
        assert_eq!(keep_unit("Step", Some("V"), &limits), "Step");
    }
}
