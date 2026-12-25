//! No command writes a body whose lines wait for one another when every body of the text before had a canonical order (spec
//! 5.2). A body in a cycle has none, and `check` refuses it (`LC4001`), even when only a unit, a category or an element closes it. A
//! command that refuses a wire looks for a cycle through that wire; here the text that the command would write is asked,
//! whatever closed the cycle.

use labcraft_format::{BodyOrders, canonical_orders, read};
use labcraft_graph::{Decl, Function};
use labcraft_types::{Interner, Limits};

use crate::{EditError, Edited, Files, scope};

/// `wire.cycle` when a text of `edited` has a body in a cycle, unless a body of that file had no order before the command: a
/// cycle, or a name or a label defined twice, is repaired one command at a time. A new file had no body, so its text is judged.
/// The error is about what the command writes, so it names no parameter.
pub(crate) fn refuse(files: &Files, edited: Edited, limits: &Limits) -> Result<Edited, EditError> {
    for (path, text) in &edited.texts {
        let Some(line) = waiting(text, limits) else { continue };
        let before = files.get(path).and_then(|before| orders_of(before, limits));
        if before.is_some_and(|(_, orders, _)| orders.has_unorderable()) {
            continue;
        }
        return Err(EditError::new(
            "wire.cycle",
            format!(
                "{line} would wait for itself, through other lines: a line waits for each name it reads, that of a unit or a category too (spec 5.2)"
            ),
        ));
    }
    Ok(edited)
}

/// The first line of a cycle of the function that `text` holds, as a message names it. None when there is no cycle, no
/// function, or a text that does not read, which is not to be said here.
fn waiting(text: &str, limits: &Limits) -> Option<String> {
    let (function, orders, names) = orders_of(text, limits)?;
    let line = orders.cycle(&function.body)?;
    let label = || line.label.map(|label| format!("`#{}`", crate::cut(names.resolve(label.name))));
    Some(scope::line_name(line).map(|name| format!("`{}`", crate::cut(names.resolve(name)))).or_else(label).unwrap_or_else(|| "a line".to_owned()))
}

/// The function that `text` holds, with the orders of its bodies and its names. None when the text holds no function or does
/// not read.
fn orders_of(text: &str, limits: &Limits) -> Option<(Function, BodyOrders, Interner)> {
    let mut names = Interner::new();
    let Decl::Function(function) = read(text.as_bytes(), &mut names, limits).file?.decl else { return None };
    let orders = canonical_orders(&function.body, &function.signature, &names);
    Some((function, orders, names))
}
