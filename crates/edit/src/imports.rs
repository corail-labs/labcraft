//! The `use` that a command adds (commands.md 9.2, spec R-1): a value of the function that bears the name of the library
//! it imports is renamed (N-14), with its readers and its entries of `layout`, in the same step, and `renamed` says so; an
//! input or an output of that name, or a name that the caller gave, is `name.taken`, and nothing is written (decisions of
//! the owner, 2026-11-23).

use std::collections::BTreeSet;

use labcraft_graph::{Arg, Arm, Constant, Operand, Path, Pattern, TypeExpr};
use labcraft_types::Limits;

use crate::model::Edit;
use crate::names::{fresh, rename_everywhere, taken};
use crate::scope::{self, Bound};
use crate::{EditError, Edited, Judge, Renamed};

/// The libraries that the `use` lines of the file import, by the name that a value would hide: `a` for `use a.b`.
pub(crate) fn imported(edit: &Edit) -> BTreeSet<String> {
    edit.file.uses.iter().map(|used| edit.text(used.path.first).to_owned()).collect()
}

/// After a command: the values named after a library that it imported, and that `before` did not, renamed. `given` is
/// the name that the caller gave to what the command makes, if any.
pub(crate) fn follow(edit: &mut Edit, before: &BTreeSet<String>, given: Option<&str>, edited: &mut Edited) -> Result<(), EditError> {
    let new: Vec<String> = imported(edit).into_iter().filter(|library| !before.contains(library)).collect();
    rename_values(edit, &new, given, &BTreeSet::new(), edited)
}

/// `follow` on a text that a command has made, read again: what `node.add` with `into` gives, when it imported a library.
pub(crate) fn follow_text(path: &str, text: &str, before: &BTreeSet<String>, limits: &Limits, edited: &mut Edited) -> Result<String, EditError> {
    let mut edit = Edit::read(path, text, limits)?;
    follow(&mut edit, before, None, edited)?;
    edit.finish()
}

/// Imports the libraries that a constant names, before it is written (`import`). `given` is the name that the caller
/// gave to what the command makes: it is never renamed, and a value renamed does not take it.
pub(crate) fn import_operand(
    edit: &mut Edit,
    judge: &dyn Judge,
    operand: &Operand,
    given: Option<&str>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    let mut paths = BTreeSet::new();
    paths_of_operand(edit, operand, &mut paths);
    import(edit, judge, &paths, given, &given.map(str::to_owned).into_iter().collect(), edited)
}

/// `import_operand` for the default value of an input (spec 4): a variant with its values and a struct too. `input` is
/// the input that the command adds, if it adds one: a value renamed does not take its name.
pub(crate) fn import_constant(
    edit: &mut Edit,
    judge: &dyn Judge,
    constant: &Constant,
    input: Option<&str>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    let mut paths = BTreeSet::new();
    match constant {
        Constant::Operand(operand) => paths_of_operand(edit, operand, &mut paths),
        Constant::Call(call) => {
            push_path(edit, &call.callee, &mut paths);
            for arg in &call.args {
                if let Arg::Value { value, .. } = arg {
                    paths_of_operand(edit, value, &mut paths);
                }
            }
        }
        Constant::Struct(built) => {
            push_path(edit, &built.path, &mut paths);
            built.fields.iter().for_each(|field| paths_of_operand(edit, &field.value, &mut paths));
        }
    }
    import(edit, judge, &paths, None, &input.map(str::to_owned).into_iter().collect(), edited)
}

/// Imports the libraries that the type arguments of a call name (`node.set_types`, `node.add` with `queue.new<power.Reading>`),
/// as `import_operand` does for a constant. `given` is the name that the caller gave to what the command makes, if any.
pub(crate) fn import_types(
    edit: &mut Edit,
    judge: &dyn Judge,
    types: &[TypeExpr],
    given: Option<&str>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    let mut paths = BTreeSet::new();
    let mut work: Vec<&TypeExpr> = types.iter().collect();
    // A type nests as deep as the grammar let it: walked with a list, not by recursion.
    while let Some(ty) = work.pop() {
        match ty {
            TypeExpr::Named(named) => {
                push_path(edit, &named.path, &mut paths);
                work.extend(&named.args);
            }
            TypeExpr::Array(array) => work.push(&array.element),
            TypeExpr::Struct(structure) => work.extend(structure.fields.iter().map(|field| &field.ty)),
            TypeExpr::Enum(enumeration) => work.extend(enumeration.variants.iter().flat_map(|variant| &variant.payload)),
            TypeExpr::Fn(function) => {
                work.extend(function.params.iter().map(|param| &param.ty));
                work.extend(&function.outputs);
            }
        }
    }
    import(edit, judge, &paths, given, &given.map(str::to_owned).into_iter().collect(), edited)
}

/// Imports the libraries of the enumerations that the patterns of an arm name (`structure.add_arm`,
/// `structure.set_patterns`), as `import_operand` does for a constant. A value renamed takes no name that the patterns
/// bind, which would hide it from the arm (R-3); a pattern that binds the name of a library it brings is refused (R-1).
pub(crate) fn import_patterns(edit: &mut Edit, judge: &dyn Judge, arm: &Arm, edited: &mut Edited) -> Result<(), EditError> {
    let mut paths = BTreeSet::new();
    let mut binds = BTreeSet::new();
    for pattern in arm.patterns() {
        if let Pattern::Variant { path, .. } = pattern {
            push_path(edit, path, &mut paths);
        }
        binds.extend(pattern.bindings().iter().map(|binding| edit.text(binding.name).to_owned()));
    }
    let before = imported(edit);
    import(edit, judge, &paths, None, &binds, edited)?;
    match imported(edit).into_iter().find(|library| !before.contains(library) && binds.contains(library)) {
        Some(library) => Err(EditError::new(
            "name.taken",
            format!("`{library}` is the name of the library that this pattern imports, which a value cannot bear (R-1): bind another name"),
        )
        .of("patterns")),
        None => Ok(()),
    }
}

/// The paths of two names or more that a constant writes (commands.md 9.2), each as the text writes it: the paths that
/// may name a library, `serial.StopBits.Two`, `visa.read`, `Verdict.Pass` or `p.volts` alike. `Judge::library_of_path`
/// tells which do. A bare name is a value, never a library.
fn paths_of_operand(edit: &Edit, operand: &Operand, paths: &mut BTreeSet<String>) {
    match operand {
        Operand::Path(path) => push_path(edit, path, paths),
        Operand::Array(_, values) => values.iter().for_each(|value| paths_of_operand(edit, value, paths)),
        Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Bracket(..) | Operand::Hole(_) => {}
    }
}

fn push_path(edit: &Edit, path: &Path, paths: &mut BTreeSet<String>) {
    if path.rest.is_empty() {
        return;
    }
    let mut text = edit.text(path.first).to_owned();
    for name in &path.rest {
        text.push('.');
        text.push_str(edit.text(*name));
    }
    paths.insert(text);
}

/// Adds the `use` line of each library that a path of `paths` names (`Judge::library_of_path`) and that the file does
/// not import yet, and first renames each value named after one (R-1), as `follow` does: before the constant that names
/// it is written, so that its path keeps naming the library and is not renamed as a read of the value (`fragment.paste`
/// does the same). A path whose first name names no library known is written as it is: nothing is imported or renamed.
/// The names that the command gives come first (commands.md 9.2): a renamed value takes none of `coming`.
fn import(
    edit: &mut Edit,
    judge: &dyn Judge,
    paths: &BTreeSet<String>,
    given: Option<&str>,
    coming: &BTreeSet<String>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    if paths.is_empty() {
        return Ok(());
    }
    let before = imported(edit);
    // The names that the function binds, its inputs included: a path that starts with one names a library only when the
    // rest of it is found there (decision of the owner, 2026-12-03).
    let values: BTreeSet<String> =
        edit.function().map(|function| scope::values(function).iter().map(|value| edit.text(value.name).to_owned()).collect()).unwrap_or_default();
    let mut new = Vec::new();
    for path in paths {
        let first = path.split_once('.').map_or(path.as_str(), |(first, _)| first);
        let Some(library) = judge.library_of_path(&edit.path, path, values.contains(first)) else { continue };
        if !crate::add::add_use(edit, &library) {
            continue;
        }
        let first = library.split_once('.').map_or(library.as_str(), |(first, _)| first).to_owned();
        if !before.contains(&first) && !new.contains(&first) {
            new.push(first);
        }
    }
    rename_values(edit, &new, given, coming, edited)
}

/// Renames the values of the function named after one of `libraries`, each to a name free in the function and outside
/// `also_taken`: the names that a paste is about to bring.
pub(crate) fn rename_values(
    edit: &mut Edit,
    libraries: &[String],
    given: Option<&str>,
    also_taken: &BTreeSet<String>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    for library in libraries {
        // A file of a type has no values.
        let Some(function) = edit.function() else { return Ok(()) };
        let terminal = if function.signature.params.iter().any(|param| edit.text(param.name) == library) {
            Some("an input")
        } else if function.signature.outputs.iter().any(|output| edit.text(output.name) == library) {
            Some("an output")
        } else {
            None
        };
        if let Some(terminal) = terminal {
            return Err(EditError::new(
                "name.taken",
                format!(
                    "`{library}` is {terminal} of the function, and a value cannot bear the name of the library `{library}` that this \
                     command imports (R-1): rename it first (`signature.rename`)"
                ),
            ));
        }
        if !scope::values(function).iter().any(|value| value.bound != Bound::Input && edit.text(value.name) == library) {
            continue;
        }
        if given == Some(library.as_str()) {
            return Err(EditError::new(
                "name.taken",
                format!("`{library}` is the name of the library that this command imports, which a value cannot bear (R-1)"),
            )
            .of("name"));
        }
        let mut free = taken(edit);
        free.extend(also_taken.iter().cloned());
        // One name for all of them: the values that hid one another (R-3) still do.
        let new = fresh(library, &free);
        let from = edit.intern(library);
        let to = edit.intern(&new);
        rename_everywhere(edit, from, to)?;
        // What the command named after the library, before it imported it, bears the new name too.
        for name in edited.names.values_mut().chain(edited.lists.values_mut().flatten()).filter(|name| *name == library) {
            name.clone_from(&new);
        }
        for renamed in edited.renamed.iter_mut().filter(|renamed| renamed.to == *library) {
            renamed.to.clone_from(&new);
        }
        edited.renamed.push(Renamed { file: edit.path.clone(), from: library.clone(), to: new });
    }
    Ok(())
}
