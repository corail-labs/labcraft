//! The commands of a type (commands.md 6.7, "Functions, signatures and types"): the fields of a struct, the variants of an
//! enumeration, both called its members, the type that an alias names, and its documentation. The uses of the type are
//! left as they are, but for a rename, which follows every use of the member that the check knows
//! ([`Judge::places_of_member`]), in one step over the files of the project.

use labcraft_check::MemberPlaces;
use labcraft_format::{is_name, read};
use labcraft_graph::{Attached, Decl, EnumType, Field, LayoutKind, Path, StructType, Terminal, TypeDecl, TypeExpr, VariantDecl};
use labcraft_types::{Interner, Limits, Name};

use crate::model::Edit;
use crate::refs::nearest;
use crate::whole::{Parsed, set_segment};
use crate::{EditError, Edited, Files, Judge, Op, cut};

/// Applies an operation on the type of a `.lct`; `None` for an operation on a function.
pub(crate) fn apply(files: &Files, path: &str, text: &str, op: &Op, judge: &dyn Judge, limits: &Limits) -> Option<Result<Edited, EditError>> {
    let mut edited = Edited::default();
    let changed = match op {
        Op::TypeRenameMember { member, name, .. } => return Some(rename(files, path, text, member, name, judge, limits)),
        Op::TypeAddMember { name, ty, values, position, .. } => Edit::read_type(path, text, limits).and_then(|mut edit| {
            add(&mut edit, judge, name, ty.as_deref(), values.as_deref(), *position, &mut edited)?;
            Ok(edit)
        }),
        Op::TypeSetMember { member, ty, values, .. } => Edit::read_type(path, text, limits).and_then(|mut edit| {
            set(&mut edit, judge, member, ty.as_deref(), values.as_deref(), &mut edited)?;
            Ok(edit)
        }),
        Op::TypeMoveMember { member, position, .. } => Edit::read_type(path, text, limits).and_then(|mut edit| {
            change_place(&mut edit, member, *position)?;
            Ok(edit)
        }),
        Op::TypeRemoveMember { member, .. } => Edit::read_type(path, text, limits).and_then(|mut edit| {
            remove(&mut edit, member)?;
            Ok(edit)
        }),
        Op::TypeSetAlias { ty, .. } => Edit::read_type(path, text, limits).and_then(|mut edit| {
            set_alias(&mut edit, judge, ty, &mut edited)?;
            Ok(edit)
        }),
        Op::TypeSetDoc { doc, .. } => Edit::read_type(path, text, limits).and_then(|mut edit| {
            crate::signature::set_doc_of(&mut declaration(&mut edit)?.comments, doc)?;
            Ok(edit)
        }),
        _ => return None,
    };
    Some(changed.and_then(Edit::finish).map(|new_text| {
        if new_text != text {
            edited.texts.insert(path.to_owned(), new_text);
        }
        edited
    }))
}

/// The type that `path` declares, its members' names in order (`type.uses` and the window ask them); `None` for an alias
/// or an opaque type, which have no member.
pub fn members_of(path: &str, text: &str, limits: &Limits) -> Result<Option<Vec<String>>, EditError> {
    let edit = Edit::read_type_or(path, text, limits, "its uses cannot be found")?;
    let Decl::Type(declared) = &edit.file.decl else { return Ok(None) };
    Ok(names_of(&declared.ty).map(|names| names.into_iter().map(|name| edit.text(name).to_owned()).collect()))
}

/// `edit.unknown` for a name that is none of the members of a type, with the nearest.
pub fn unknown_member(member: &str, known: &[String]) -> EditError {
    EditError::new("edit.unknown", format!("the type has no field and no variant `{}`", cut(member))).of("member").expecting(nearest(member, known))
}

/// The refusal of what asks the uses of a type that `check` cannot tell: the type of `path`, or one that it holds, has an
/// error, in the file `fault` when it is known.
pub fn uses_unknown(path: &str, fault: Option<&str>) -> EditError {
    let what = match fault {
        Some(fault) if fault == path => format!("`{path}` has an error of its own"),
        Some(fault) => format!("`{path}` holds a type that has an error, in `{fault}`"),
        None => format!("`{path}`, or a type that it holds, has an error"),
    };
    EditError::invalid("file", format!("{what}, so its uses cannot be found: mend it first (`library.check` says what)"))
}

/// What the text of a `.lct` declares, as these commands take it.
enum Members<'a> {
    Struct(&'a mut StructType),
    Enum(&'a mut EnumType),
}

fn declaration(edit: &mut Edit) -> Result<&mut TypeDecl, EditError> {
    match &mut edit.file.decl {
        Decl::Type(declared) => Ok(declared),
        Decl::Function(_) | Decl::Extern(_) => Err(EditError::internal("the file lost its type")),
    }
}

fn members(edit: &mut Edit) -> Result<Members<'_>, EditError> {
    match &mut declaration(edit)?.ty {
        TypeExpr::Struct(structure) => Ok(Members::Struct(structure)),
        TypeExpr::Enum(enumeration) => Ok(Members::Enum(enumeration)),
        TypeExpr::Named(_) | TypeExpr::Array(_) | TypeExpr::Fn(_) => Err(EditError::invalid(
            "file",
            "the type is an alias or opaque: only a `struct` or an `enum` written in its own file has members (spec 3.2)",
        )),
    }
}

fn names_of(ty: &TypeExpr) -> Option<Vec<Name>> {
    match ty {
        TypeExpr::Struct(structure) => Some(structure.fields.iter().map(|field| field.name).collect()),
        TypeExpr::Enum(enumeration) => Some(enumeration.variants.iter().map(|variant| variant.name).collect()),
        TypeExpr::Named(_) | TypeExpr::Array(_) | TypeExpr::Fn(_) => None,
    }
}

/// The names of the members, in order, for a type that has some.
fn member_names(edit: &mut Edit) -> Result<Vec<Name>, EditError> {
    members(edit)?;
    Ok(names_of(&declaration(edit)?.ty).unwrap_or_default())
}

/// The place of the member named `member`, the first of them.
fn find(edit: &mut Edit, member: &str) -> Result<usize, EditError> {
    let known = member_names(edit)?;
    let wanted = edit.names.find(member);
    if let Some(at) = known.iter().position(|name| Some(*name) == wanted) {
        return Ok(at);
    }
    let known: Vec<String> = known.into_iter().map(|name| edit.text(name).to_owned()).collect();
    Err(unknown_member(member, &known))
}

/// A name that a member takes: one name of the language, that no other member bears.
fn free_name(edit: &mut Edit, name: &str, except: Option<Name>) -> Result<Name, EditError> {
    if !is_name(name) {
        return Err(EditError::new(
            "name.invalid",
            format!("`{}` is not a name: a letter, then letters, digits and `_`, and no reserved word", cut(name)),
        )
        .of("name"));
    }
    let known = member_names(edit)?;
    let name = edit.intern(name);
    if known.contains(&name) && except != Some(name) {
        return Err(EditError::new("name.taken", format!("the type already has a member `{}`", cut(edit.text(name)))).of("name"));
    }
    Ok(name)
}

/// `text`, one type as a file writes it, read as the declaration `type T = {before}{text}{after}` reads it: one
/// declaration and nothing after it, with no comment, which the type alone would lose. Refused with what the parser says,
/// or with nothing to add.
pub(crate) fn one_type(text: &str, (before, after): (&str, &str), names: &mut Interner, limits: &Limits) -> Result<TypeExpr, String> {
    let text = text.trim();
    // A comma after the type would be that of the list around it.
    if text.is_empty() || text.ends_with(',') || text.contains(['\n', '\r']) {
        return Err(String::new());
    }
    let wrapped = format!("labcraft 1\n\ntype T = {before}{text}{after}\n");
    let reading = read(wrapped.as_bytes(), names, limits);
    if let Some(why) = reading.report.diagnostics().first() {
        return Err(why.message.clone());
    }
    let file = reading.file.filter(|file| file.panel.is_none() && file.layout.is_none() && file.terminals.is_none() && file.icon.is_none());
    match file.map(|file| file.decl) {
        Some(Decl::Type(declared)) if declared.comments == Attached::default() => Ok(declared.ty),
        _ => Err(String::new()),
    }
}

/// A type as a file writes it, read where it goes, so that its depth is judged as it will be: `before` and `after` are what
/// the declaration holds around it, and `take` takes it out of them. It comes with the library that it names, as the type
/// of an input does (commands.md 9.2).
fn type_in(
    edit: &mut Edit,
    judge: &dyn Judge,
    text: &str,
    parameter: &'static str,
    (before, after): (&str, &str),
    take: fn(TypeExpr) -> Option<TypeExpr>,
    edited: &mut Edited,
) -> Result<TypeExpr, EditError> {
    let shown = text.trim();
    let refused = |why: &str| {
        let why = if why.is_empty() { String::new() } else { format!(": {why}") };
        EditError::invalid(parameter, format!("`{}` is not one type of the language (spec 3.2){why}", cut(shown)))
    };
    let limits = edit.limits().clone();
    let read = one_type(text, (before, after), &mut edit.names, &limits).map_err(|why| refused(&why))?;
    let ty = take(read).ok_or_else(|| refused(""))?;
    if matches!(&ty, TypeExpr::Named(named) if named.path.rest.is_empty() && edit.text(named.path.first) == "opaque") {
        return Err(refused("`opaque` is the whole of a declaration"));
    }
    crate::imports::import_types(edit, judge, std::slice::from_ref(&ty), None, edited)?;
    Ok(ty)
}

/// The type of a field, `f64[V]`.
fn field_type(edit: &mut Edit, judge: &dyn Judge, text: &str, edited: &mut Edited) -> Result<TypeExpr, EditError> {
    let take = |ty| match ty {
        TypeExpr::Struct(StructType { fields, end, .. }) if end.is_empty() => match <[Field; 1]>::try_from(fields) {
            Ok([field]) if field.comments == Attached::default() => Some(field.ty),
            _ => None,
        },
        _ => None,
    };
    type_in(edit, judge, text, "type", ("struct {\n    m: ", "\n}"), take, edited)
}

/// The types of the values of a variant, each as the text writes it.
fn value_types(edit: &mut Edit, judge: &dyn Judge, values: &[String], edited: &mut Edited) -> Result<Vec<TypeExpr>, EditError> {
    let take = |ty| match ty {
        TypeExpr::Enum(EnumType { variants, end, .. }) if end.is_empty() => match <[VariantDecl; 1]>::try_from(variants) {
            Ok([variant]) if variant.comments == Attached::default() => <[TypeExpr; 1]>::try_from(variant.payload).ok().map(|[value]| value),
            _ => None,
        },
        _ => None,
    };
    values.iter().map(|text| type_in(edit, judge, text, "values", ("enum {\n    M(", ")\n}"), take, edited)).collect()
}

/// `type.add_member`: a field of `ty`, or a variant that holds `values`, at `position`, or the last.
fn add(
    edit: &mut Edit,
    judge: &dyn Judge,
    name: &str,
    ty: Option<&str>,
    values: Option<&[String]>,
    position: Option<u64>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    let is_struct = matches!(members(edit)?, Members::Struct(_));
    let count = member_names(edit)?.len();
    let name = free_name(edit, name, None)?;
    let at = match position {
        None => count,
        Some(position) => place(position, count)?,
    };
    if is_struct {
        let ty = field_type(edit, judge, type_of_field(ty, values)?, edited)?;
        let field = Field { id: edit.id(), comments: Attached::default(), name, ty };
        if let Members::Struct(structure) = members(edit)? {
            structure.fields.insert(at, field);
        }
    } else {
        refuse_type_of_variant(ty)?;
        let payload = value_types(edit, judge, values.unwrap_or_default(), edited)?;
        let variant = VariantDecl { id: edit.id(), comments: Attached::default(), name, payload };
        if let Members::Enum(enumeration) = members(edit)? {
            enumeration.variants.insert(at, variant);
        }
    }
    edited.names.insert("member", edit.text(name).to_owned());
    Ok(())
}

/// `type` of a field, which takes no `values`.
fn type_of_field<'t>(ty: Option<&'t str>, values: Option<&[String]>) -> Result<&'t str, EditError> {
    if values.is_some() {
        return Err(EditError::invalid("values", "a field has a `type`, and no `values`: only a variant of an enumeration holds values"));
    }
    ty.ok_or_else(|| EditError::new("params.missing", "a field of a struct needs its `type`").of("type"))
}

fn refuse_type_of_variant(ty: Option<&str>) -> Result<(), EditError> {
    match ty {
        Some(_) => Err(EditError::invalid("type", "a variant has no `type`: `values` gives the types of the values that it holds")),
        None => Ok(()),
    }
}

/// A position from 0 to `last`.
fn place(position: u64, last: usize) -> Result<usize, EditError> {
    usize::try_from(position)
        .ok()
        .filter(|position| *position <= last)
        .ok_or_else(|| EditError::invalid("position", format!("`position` is from 0 to {last} here")))
}

/// `type.set_member`: the type of a field, or the types of the values of a variant.
fn set(edit: &mut Edit, judge: &dyn Judge, member: &str, ty: Option<&str>, values: Option<&[String]>, edited: &mut Edited) -> Result<(), EditError> {
    let at = find(edit, member)?;
    if matches!(members(edit)?, Members::Struct(_)) {
        let ty = field_type(edit, judge, type_of_field(ty, values)?, edited)?;
        if let Members::Struct(structure) = members(edit)?
            && let Some(field) = structure.fields.get_mut(at)
        {
            field.ty = ty;
        }
        return Ok(());
    }
    refuse_type_of_variant(ty)?;
    let Some(values) = values else {
        return Err(EditError::new("params.missing", "a variant needs `values`, the types of the values that it holds, `[]` for none").of("values"));
    };
    let payload = value_types(edit, judge, values, edited)?;
    if let Members::Enum(enumeration) = members(edit)?
        && let Some(variant) = enumeration.variants.get_mut(at)
    {
        variant.payload = payload;
    }
    Ok(())
}

/// `type.move_member`: the member, its comments with it, is at `position` after the command.
fn change_place(edit: &mut Edit, member: &str, position: u64) -> Result<(), EditError> {
    let from = find(edit, member)?;
    let last = member_names(edit)?.len().saturating_sub(1);
    let to = place(position, last)?;
    match members(edit)? {
        Members::Struct(structure) => shift(&mut structure.fields, from, to),
        Members::Enum(enumeration) => shift(&mut enumeration.variants, from, to),
    }
    Ok(())
}

fn shift<T>(list: &mut [T], from: usize, to: usize) {
    if let Some(between) = list.get_mut(from.min(to)..=from.max(to)) {
        if from < to { between.rotate_left(1) } else { between.rotate_right(1) }
    }
}

/// `type.remove_member`: the member and its comments.
fn remove(edit: &mut Edit, member: &str) -> Result<(), EditError> {
    let at = find(edit, member)?;
    match members(edit)? {
        Members::Struct(structure) if structure.fields.len() > 1 => drop(structure.fields.remove(at)),
        Members::Enum(enumeration) if enumeration.variants.len() > 1 => drop(enumeration.variants.remove(at)),
        Members::Struct(_) => {
            return Err(EditError::invalid("member", format!("`{}` is the last field of the struct, which needs one (spec 14.3)", cut(member))));
        }
        Members::Enum(_) => {
            return Err(EditError::invalid(
                "member",
                format!("`{}` is the last variant of the enumeration, which needs one (spec 14.3)", cut(member)),
            ));
        }
    }
    Ok(())
}

/// `type.set_alias`: another type for an alias, which stays one.
fn set_alias(edit: &mut Edit, judge: &dyn Judge, ty: &str, edited: &mut Edited) -> Result<(), EditError> {
    let declared = declaration(edit)?;
    let what = match &declared.ty {
        TypeExpr::Struct(_) => Some("a struct"),
        TypeExpr::Enum(_) => Some("an enumeration"),
        TypeExpr::Named(named) if named.path.rest.is_empty() => {
            Some(named.path.first).filter(|name| edit.names.resolve(*name) == "opaque").map(|_| "opaque")
        }
        TypeExpr::Named(_) | TypeExpr::Array(_) | TypeExpr::Fn(_) => None,
    };
    if let Some(what) = what {
        return Err(EditError::invalid("file", format!("the type is {what}, not an alias of another type (spec 3.2)")));
    }
    let ty = type_in(edit, judge, ty, "type", ("", ""), Some, edited)?;
    if matches!(ty, TypeExpr::Struct(_) | TypeExpr::Enum(_)) {
        return Err(EditError::invalid("type", "a `struct` or an `enum` makes a type of its own, and an alias names one that exists (spec 3.2)"));
    }
    declaration(edit)?.ty = ty;
    Ok(())
}

/// `type.rename_member`: the member in its declaration, and every use of it in the project.
fn rename(files: &Files, path: &str, text: &str, member: &str, new: &str, judge: &dyn Judge, limits: &Limits) -> Result<Edited, EditError> {
    let mut edit = Edit::read_type(path, text, limits)?;
    let at = find(&mut edit, member)?;
    let old = member_names(&mut edit)?.get(at).copied().ok_or_else(|| EditError::internal("a member that went"))?;
    let new_name = free_name(&mut edit, new, Some(old))?;
    let (old_text, new_text) = (edit.text(old).to_owned(), edit.text(new_name).to_owned());
    let mut edited = Edited::default();
    edited.names.insert("member", new_text.clone());
    if old == new_name {
        return Ok(edited);
    }
    let places = judge.places_of_member(path, &old_text).map_err(|fault| uses_unknown(path, fault.as_deref()))?;
    match members(&mut edit)? {
        Members::Struct(structure) => structure.fields.iter_mut().filter(|field| field.name == old).for_each(|field| field.name = new_name),
        Members::Enum(enumeration) => {
            enumeration.variants.iter_mut().filter(|variant| variant.name == old).for_each(|variant| variant.name = new_name)
        }
    }
    edited.texts.insert(path.to_owned(), edit.finish()?);
    let changed =
        |path: &str| EditError::new("file.stale", format!("`{path}` changed while its uses were looked for: run the command again")).of("file");
    if let Some((missing, _)) = places.iter().find(|(used, places)| !places.is_empty() && files.get(used).is_none()) {
        return Err(changed(missing));
    }
    // A function written in a `.lct` by mistake (`LC0103`) is checked all the same, and holds uses.
    for (other, other_text) in files.iter().filter(|(other, _)| *other != path) {
        match places.get(other) {
            Some(places) if places.is_empty() => {}
            Some(places) => {
                let written = rename_in(other, other_text, places, &old_text, &new_text, limits)?.ok_or_else(|| changed(other))?;
                if written != other_text {
                    edited.texts.insert(other.to_owned(), written);
                }
            }
            // The check did not read it. A use writes the name: only such a file stops the rename, when it does not parse
            // (commands.md 6.7).
            None if other.ends_with(".lcf") && crate::writes_name(other_text, &old_text) => drop(Parsed::read(other, other_text, limits)?),
            None => {}
        }
    }
    Ok(edited)
}

/// The text of a file with the member `old` named `new` at each of `places`, which the check found in the same text; `None`
/// when the text has not all of them, so that it is another one, where a use would keep its old name.
fn rename_in(path: &str, text: &str, places: &MemberPlaces, old: &str, new: &str, limits: &Limits) -> Result<Option<String>, EditError> {
    let mut parsed = Parsed::read(path, text, limits)?;
    let old = parsed.names.intern(old);
    let new = parsed.names.intern(new);
    let mut renamed = 0_usize;
    let mut fields = 0_usize;
    parsed.file.members_mut(
        &mut |_, found: &mut Path| {
            if let Some(place) = places.segments.get(&found.id)
                && found.segments().nth(*place) == Some(old)
            {
                set_segment(found, *place, new);
                renamed += 1;
            }
        },
        &mut |field| {
            if places.fields.contains(&field.id) && field.name == old {
                field.name = new;
                fields += 1;
            }
        },
    );
    for item in parsed.file.layout.iter_mut().flat_map(|layout| &mut layout.items) {
        if let LayoutKind::Wire { to, .. } = &mut item.kind
            && places.inputs.contains(&to.id)
            && to.terminal == Some(Terminal::Name(old))
        {
            to.terminal = Some(Terminal::Name(new));
            renamed += 1;
        }
    }
    if renamed + fields != places.len() {
        return Ok(None);
    }
    parsed.render(limits).map(Some)
}
