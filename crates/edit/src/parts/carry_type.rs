//! `structure.set_carry_type` (#829): the type on the line of a carry (spec 6.2), written, changed or removed, the carry
//! kept with its `next`, its readers and its output, whose names do not change, so that their wires and their entries stay.

use labcraft_graph::{ClauseKind, Rhs, StatementKind};
use labcraft_types::Name;

use super::{carry_param, clauses_of, put_back, read_type, shown, structure_at};
use crate::model::Edit;
use crate::names::{fresh, taken};
use crate::scope::{self, Bound, Loc};
use crate::{EditError, Edited, Judge, TypeKind, ValueType};

/// `structure.set_carry_type`: the carry `carry` of the loop `structure` writes the type `ty`, or none, and then has that
/// of its initial value (spec 6.2). A type of a library adds its `use`, and renames a value named after that library
/// (commands.md 9.2). `check` judges what the new type does to its initial value, its `next` and its readers.
pub(crate) fn set_carry_type(
    edit: &mut Edit,
    judge: &dyn Judge,
    structure: &str,
    carry: &str,
    ty: Option<&str>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    let (loc, mut statement) = structure_at(edit, structure)?;
    let (_, name) = carry_param(edit, &statement, structure, carry)?;
    let ty = match ty {
        Some(text) => Some(read_type(edit, text).ok_or_else(|| EditError::invalid("type", format!("`{}` is not a type", shown(text))))?),
        None => None,
    };
    let (clauses, _, _) = clauses_of(&mut statement, structure)?;
    let Some(found) = clauses.iter_mut().find_map(|clause| match &mut clause.kind {
        ClauseKind::Carry(found) if found.name == name => Some(found),
        _ => None,
    }) else {
        return Err(EditError::internal("a carry that went"));
    };
    // A hole or `[]` gives no type: the type on the line is the only one the carry has (spec 6.2), as `structure.add_carry`
    // asks for it.
    if ty.is_none() && found.value.gives_no_type() {
        let carry = crate::cut(edit.text(name));
        return Err(EditError::invalid("type", format!("The carry `{carry}` starts from a value that gives it no type: it keeps the one it writes")));
    }
    // Asked of the check before the change, on the canonical text, and again after it.
    let before = match ty.is_none() && found.ty.is_some() {
        true => Some(carry_type(edit, judge, &loc, name)?),
        false => None,
    };
    found.ty = ty.clone();
    put_back(edit, &loc, statement)?;
    if let Some(before) = before {
        keeps_its_type(edit, judge, &loc, name, before)?;
    }
    // The libraries that the type names, and a value named after one of them renamed (commands.md 9.2), once the type is
    // written, as for the type arguments of a call.
    crate::imports::import_types(edit, judge, &ty.into_iter().collect::<Vec<_>>(), None, edited)
}

/// The type of the carry `name` of the loop at `loc` as the check gives it, asked on a copy of the canonical text where
/// the carry alone bears a name of its own: the type of a carry is on its line alone (spec 6.2), and an output of the
/// loop of the name of the carry, of another carry or of the function, would be found first, of another type. Unknown
/// when the check does not find it.
fn carry_type(edit: &Edit, judge: &dyn Judge, loc: &Loc, name: Name) -> Result<ValueType, EditError> {
    let mut probe = edit.clone();
    let alone = fresh(&format!("{}_alone", edit.text(name)), &taken(edit));
    let renamed = probe.intern(&alone);
    let Some(statement) = scope::statement_mut(probe.body_function_mut()?, loc) else { return Ok(ValueType::default()) };
    let clauses = match &mut statement.kind {
        StatementKind::Binding { value: Rhs::For(each), .. } => &mut each.clauses,
        StatementKind::Binding { value: Rhs::Loop(repeat), .. } => &mut repeat.clauses,
        _ => return Ok(ValueType::default()),
    };
    for clause in clauses.iter_mut() {
        if let ClauseKind::Carry(carry) = &mut clause.kind
            && carry.name == name
        {
            carry.name = renamed;
        }
    }
    let text = probe.render()?;
    let again = Edit::read(&edit.path, &text, edit.limits())?;
    let (Some(function), Some(wanted)) = (again.function(), again.names.find(&alone)) else { return Ok(ValueType::default()) };
    let line = scope::values(function).into_iter().find_map(|value| match &value.bound {
        Bound::Head(at, _) if value.name == wanted => again.lines.get(at).copied(),
        _ => None,
    });
    Ok(line.map(|line| judge.value_type(&edit.path, &text, line, &alone)).unwrap_or_default())
}

/// A carry that no longer writes its type has that of its initial value (spec 6.2, 3.4): refused when `check` gives it
/// another one than it had, which would change what the loop computes without a word (`carry n: f64 = 100` becomes an
/// `i32`, and `core.div` divides integers; decision of the owner, 2026-12-22, as for `structure.inline_carry`). Both types
/// are asked of the check, before and after, on the canonical text; when it gives either none, `check` judges the result.
fn keeps_its_type(edit: &Edit, judge: &dyn Judge, loc: &Loc, name: Name, before: ValueType) -> Result<(), EditError> {
    let after = carry_type(edit, judge, loc, name)?;
    if before.kind == TypeKind::Unknown || after.kind == TypeKind::Unknown || before.shown == after.shown {
        return Ok(());
    }
    let shown = crate::cut;
    Err(EditError::invalid("type", labcraft_check::carry_keeps_its_type(&shown(&after.shown), &shown(edit.text(name)), &shown(&before.shown))))
}
