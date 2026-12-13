//! The type arguments of a call (spec 3.5): `node.set_types` writes them (commands.md 9.10), and `node.add` writes those that
//! its `call` gives, `queue.new<f64[A]>`. Only a call of a generic function takes them, as many as it has type variables at
//! most; what a type does to the wires, `check` says (`LC3001`, `LC3019`). A type of a library adds its `use`, and the value
//! named after that library is renamed after the command, as for any `use` a command adds (9.2).

use labcraft_format::read;
use labcraft_graph::{Call, Decl, Rhs, Statement, StatementKind, TypeExpr};

use crate::model::Edit;
use crate::refs::{NodeName, node};
use crate::scope;
use crate::wire::edit_node_text;
use crate::{Callable, EditError, Edited, Judge, Kind, Lookup, cut};

/// `node.set_types`: `types` replace the type arguments of the call that `node_name` names; none removes them.
pub(crate) fn set(edit: &mut Edit, judge: &dyn Judge, node_name: &str, types: &[String], edited: &mut Edited) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    let loc = node(edit, &function, &NodeName::parse(node_name), "node")?;
    let statement = scope::statement(&function, &loc).ok_or_else(|| EditError::internal("a node that went"))?;
    let Some(call) = call_of(statement) else {
        return Err(EditError::invalid(
            "node",
            format!("`{}` is not a call: only a call of a generic function takes type arguments (spec 3.5)", cut(node_name)),
        ));
    };
    let callee = edit_node_text(edit, call);
    let generics = match judge.callable(&edit.path, &callee) {
        Lookup::Found(callable) => generics_of(&callable),
        Lookup::Unknown(_) => 0,
    };
    check_count(generics, &callee, types.len(), ("node", "types"))?;
    let mut read = Vec::with_capacity(types.len());
    for text in types {
        read.push(read_type(edit, text)?);
    }
    crate::imports::import_types(edit, judge, &read, None, edited)?;
    let function_mut = edit.body_function_mut()?;
    let statement_mut = scope::statement_mut(function_mut, &loc).ok_or_else(|| EditError::internal("a node that went"))?;
    let call_mut = call_of_mut(statement_mut).ok_or_else(|| EditError::internal("a call that went"))?;
    call_mut.type_args = read.into_boxed_slice();
    Ok(())
}

/// What `node.add` reads of its `call`: the name of what it calls, and the text between `<` and `>` when it gives type
/// arguments (`queue.new<f64[A]>`).
pub(crate) fn split(call: &str) -> Result<(&str, Option<&str>), EditError> {
    let Some((name, rest)) = call.split_once('<') else { return Ok((call, None)) };
    let Some(inner) = rest.strip_suffix('>') else {
        return Err(EditError::invalid("call", format!("`{}` opens its type arguments with `<` and does not close them with `>`", cut(call))));
    };
    Ok((name.trim_end(), Some(inner)))
}

/// The type arguments that `node.add` writes, read from the text between `<` and `>` of its `call`, judged against what it
/// calls, with the `use` of each library that they name.
pub(crate) fn of_added(
    edit: &mut Edit,
    judge: &dyn Judge,
    callable: &Callable,
    call: &str,
    text: &str,
    given: Option<&str>,
    edited: &mut Edited,
) -> Result<Vec<TypeExpr>, EditError> {
    if text.contains(['\n', '\r', '{', '}']) || text.contains("//") {
        return Err(EditError::invalid("call", format!("`{}` is not a list of types of the language (spec 3.5)", cut(text))));
    }
    // Read by the grammar, as a call that gives them: a type can hold commas of its own (`fn(f64, f64) -> (f64)`). Only that
    // call with no argument, so that a text that closes the list and goes on (`f64>(4) -> (x`) is refused, not cut.
    let wrapped = format!("labcraft 1\n\nfn f() -> () {{\n    g<{text}>()\n}}\n");
    let limits = edit.limits().clone();
    let reading = read(wrapped.as_bytes(), &mut edit.names, &limits);
    let why = reading.report.diagnostics().first().map(|diagnostic| diagnostic.message.clone());
    let types = match reading.file.map(|file| file.decl) {
        Some(Decl::Function(function)) if why.is_none() => match function.body.statements.as_slice() {
            [Statement { kind: StatementKind::Call(read), .. }] if read.args.is_empty() => read.type_args.to_vec(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    if types.is_empty() {
        let why = why.map_or_else(String::new, |why| format!(": {why}"));
        return Err(EditError::invalid("call", format!("`<{}>` is not a list of types of the language{why}", cut(text))));
    }
    check_count(generics_of(callable), call, types.len(), ("call", "call"))?;
    crate::imports::import_types(edit, judge, &types, given, edited)?;
    Ok(types)
}

/// The call of a node, if it is one: a variant construction is one too, which has no type variable.
fn call_of(statement: &Statement) -> Option<&Call> {
    match &statement.kind {
        StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => Some(call),
        _ => None,
    }
}

fn call_of_mut(statement: &mut Statement) -> Option<&mut Call> {
    match &mut statement.kind {
        StatementKind::Call(call) | StatementKind::Binding { value: Rhs::Call(call), .. } => Some(call),
        _ => None,
    }
}

/// How many type variables a call of it has: none for a struct or a variant.
fn generics_of(callable: &Callable) -> usize {
    if callable.kind == Kind::Function { callable.generics } else { 0 }
}

/// A call of a generic function takes as many type arguments as it has type variables, or fewer, which `check` judges
/// (`LC3019`), and any call takes none (`[]` removes them); anything else is `params.invalid`, on the first of `parameters`
/// for a call of no generic function and on the second for too many types.
fn check_count(generics: usize, callee: &str, given: usize, parameters: (&'static str, &'static str)) -> Result<(), EditError> {
    let callee = cut(callee);
    if given == 0 {
        return Ok(());
    }
    if generics == 0 {
        return Err(EditError::invalid(
            parameters.0,
            format!("`{callee}` is no generic function, and only a call of one takes type arguments, such as `queue.new<f64>` (spec 3.5)"),
        ));
    }
    if given > generics {
        let variables = if generics == 1 { "one type variable".to_owned() } else { format!("{generics} type variables") };
        return Err(EditError::invalid(parameters.1, format!("`{callee}` has {variables}, and {given} types are given (spec 3.5)")));
    }
    Ok(())
}

/// One type as the text writes it (`f64[A]`), read by the grammar as a parameter's, or `params.invalid` with the message of
/// the parser.
fn read_type(edit: &mut Edit, text: &str) -> Result<TypeExpr, EditError> {
    let shown = cut(text.trim());
    match crate::parts::read_param_type(edit, text) {
        Ok((ty, false)) => Ok(ty),
        Err(why) if !why.is_empty() => Err(EditError::invalid("types", format!("`{shown}` does not read: {why}"))),
        _ => Err(EditError::invalid("types", format!("`{shown}` is not one type of the language (spec 3.2)"))),
    }
}
