//! The type of a value, for `structure.surround` (commands.md 9.6): what kind of selector it is, and the variants of an
//! enumeration as a pattern writes them from the file.

use labcraft_check::Checked;
use labcraft_edit::{FieldList, FieldShape, TypeKind, ValueType, VariantShape};
use labcraft_graph::{Body, ClauseKind, Decl, Id, Rhs, SourceMap, Statement, StatementKind, Target};
use labcraft_types::{Bound, Interner, LibraryId, Name, Ty, TyId, Unit};

/// The type of the value `name` bound on `line` of the file at `index` of `checked`, or of the input `name` when `line` is 0.
pub(super) fn of(checked: &Checked, names: &Interner, index: usize, line: u32, name: &str) -> ValueType {
    match value_ty(checked, names, index, line, name) {
        Some((ty, viewer)) => describe(checked, names, ty, viewer),
        None => ValueType::default(),
    }
}

/// The fields that a path can read from that value (notation 2.7, "A field of a struct"), by their names and with their
/// types as the file writes them; none when its type is not known.
pub(super) fn fields(checked: &Checked, names: &Interner, index: usize, line: u32, name: &str) -> Option<FieldList> {
    let (ty, viewer) = value_ty(checked, names, index, line, name)?;
    if ty == TyId::ERROR {
        return None;
    }
    let shown = |field: TyId| viewer.map(|viewer| checked.types.display(field, viewer, names)).unwrap_or_default();
    let found = checked.fields_of(ty);
    let fields = found
        .list
        .into_iter()
        .map(|field| FieldShape {
            path: field.path.iter().map(|name| names.resolve(*name).to_owned()).collect(),
            ty: shown(field.ty),
            bounds: [Bound::Number, Bound::Integer, Bound::Bits].into_iter().filter(|bound| bound.holds(checked.types.get(field.ty))).collect(),
        })
        .collect();
    Some(FieldList { fields, complete: found.complete })
}

/// The type of that value, and the library of its file, which writes the types.
fn value_ty(checked: &Checked, names: &Interner, index: usize, line: u32, name: &str) -> Option<(TyId, Option<LibraryId>)> {
    let file = checked.files.get(index)?;
    let wanted = names.find(name)?;
    let Decl::Function(function) = &file.file.decl else { return None };
    let id = if line == 0 {
        function.signature.params.iter().find(|param| param.name == wanted).map(|param| param.id)
    } else {
        find(&function.body, &file.source_map, line, wanted)
    }?;
    let viewer = checked.libraries.get(file.library as usize).map(|library| library.id);
    Some((file.resolved.ty(id), viewer))
}

/// The id that binds `name` in the statement that starts on `line`: a target, a pattern, a clause or a carry.
fn find(body: &Body, map: &SourceMap, line: u32, name: Name) -> Option<Id> {
    for statement in &body.statements {
        let starts = map.span(statement.id).is_some_and(|span| span.start.line == line);
        if starts && let Some(id) = binds(statement, name) {
            return Some(id);
        }
        if let StatementKind::Binding { value, .. } = &statement.kind {
            let inner: Vec<&Body> = match value {
                Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => value.arms().iter().map(|arm| &arm.body).collect(),
                Rhs::For(each) => vec![&each.body],
                Rhs::Loop(repeat) => vec![&repeat.body],
                Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => Vec::new(),
            };
            for body in inner {
                if let Some(id) = find(body, map, line, name) {
                    return Some(id);
                }
            }
        }
    }
    None
}

fn binds(statement: &Statement, name: Name) -> Option<Id> {
    let StatementKind::Binding { targets, value } = &statement.kind else { return None };
    let target = targets.iter().find_map(|target| match target {
        Target::Name(id, found) if *found == name => Some(*id),
        _ => None,
    });
    if target.is_some() {
        return target;
    }
    match value {
        Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => value
            .arms()
            .iter()
            .flat_map(|arm| arm.patterns().flat_map(|pattern| pattern.bindings().iter()))
            .find(|binding| binding.name == name)
            .map(|binding| binding.id),
        Rhs::For(each) => each.clauses.iter().find_map(|clause| clause_binds(&clause.kind, name)),
        Rhs::Loop(repeat) => repeat.clauses.iter().find_map(|clause| clause_binds(&clause.kind, name)),
        Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => None,
    }
}

fn clause_binds(clause: &ClauseKind, name: Name) -> Option<Id> {
    match clause {
        ClauseKind::In(clause) if clause.name == name => Some(clause.id),
        ClauseKind::Carry(carry) if carry.name == name => Some(carry.id),
        _ => None,
    }
}

/// What a structure needs of a type, an alias followed to what it names.
fn describe(checked: &Checked, names: &Interner, ty: TyId, viewer: Option<LibraryId>) -> ValueType {
    let shown = viewer.map(|viewer| checked.types.display(ty, viewer, names)).unwrap_or_default();
    let private = viewer.and_then(|viewer| Some(checked.types.display(checked.types.private_in(ty, viewer)?, viewer, names)));
    // A named type stands for its definition, through its aliases; an unknown name has none.
    let (current, named) = checked.declared_definition(ty);
    let kind = match checked.types.get(current) {
        Ty::Error => TypeKind::Unknown,
        Ty::Bool => TypeKind::Bool,
        Ty::Number { kind, unit } if kind.is_integer() && *unit == Unit::ONE => TypeKind::Integer,
        Ty::String => TypeKind::Text,
        Ty::ErrorValue => TypeKind::Error,
        Ty::Array { .. } => TypeKind::Array,
        Ty::Enum(variants) => {
            let Some((library, type_name)) = named else { return ValueType { kind: TypeKind::Other, shown, private } };
            let other = (Some(library) != viewer).then(|| checked.libraries.iter().find(|found| found.id == library)).flatten();
            if other.is_some_and(|found| found.hides(type_name, viewer)) {
                return ValueType { kind: TypeKind::Enum { library: None, variants: Vec::new() }, shown, private };
            }
            let other = other.map(|found| viewer.and_then(|viewer| checked.name_from(viewer, found.id)).unwrap_or(&found.called));
            let prefix = match other {
                Some(library) => format!("{library}.{}", names.resolve(type_name)),
                None => names.resolve(type_name).to_owned(),
            };
            let variants = variants
                .iter()
                .map(|variant| VariantShape {
                    path: format!("{prefix}.{}", names.resolve(variant.name)),
                    values: variant.values.iter().map(|value| base_of(checked, names, *value)).collect(),
                })
                .collect();
            TypeKind::Enum { library: other.map(str::to_owned), variants }
        }
        _ => TypeKind::Other,
    };
    ValueType { kind, shown, private }
}

/// The base of the name of a value of a type (N-14): `step` for a `Step`, `value` for a type of spec 3.1.
fn base_of(checked: &Checked, names: &Interner, ty: TyId) -> String {
    match checked.types.get(ty) {
        Ty::Named { name, .. } => labcraft_edit::of_type(names.resolve(*name)),
        _ => "value".to_owned(),
    }
}
