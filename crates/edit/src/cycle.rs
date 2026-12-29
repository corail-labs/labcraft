//! No command writes a body whose lines wait for one another when every body of the text before had a canonical order (spec
//! 5.2). A body in a cycle has none, and `check` refuses it (`LC4001`), even when only a unit, a category or an element closes it. A
//! command that refuses a wire looks for a cycle through that wire; here the text that the command would write is asked,
//! whatever closed the cycle. The wire to a notch that `layout` places (spec 11) is in no body: `check` says when it closes one.

use std::collections::HashSet;

use labcraft_format::{BodyOrders, canonical_orders, read};
use labcraft_graph::{Decl, Function, Id, LayoutKind};
use labcraft_types::{Interner, Limits, cut_text};

use crate::{EditError, Edited, Files, Judge, scope};

/// `wire.cycle` when a text of `edited` has a body in a cycle, unless a body of that file had no order before the command: a
/// cycle, or a name or a label defined twice, is repaired one command at a time. A new file had no body, so its text is judged.
/// The error is about what the command writes, so it names no parameter.
pub(crate) fn refuse(files: &Files, edited: Edited, judge: &dyn Judge, limits: &Limits) -> Result<Edited, EditError> {
    for (path, text) in &edited.texts {
        let Some(now) = Text::read(text, limits) else { continue };
        let waiting = now.waiting();
        if waiting.is_none() && now.notches.is_empty() {
            continue;
        }
        let before = files.get(path).and_then(|before| Some((before, Text::read(before, limits)?)));
        if let Some(line) = waiting {
            if before.is_some_and(|(_, before)| before.orders.has_unorderable()) {
                continue;
            }
            return Err(EditError::new(
                "wire.cycle",
                format!(
                    "{line} would wait for itself, through other lines: a line waits for each name it reads, that of a unit or a category too (spec 5.2)"
                ),
            ));
        }
        // The same program with no notch more closes no other cycle.
        if before.as_ref().is_some_and(|(before, was)| program(before) == program(text) && was.places_all_of(&now)) {
            continue;
        }
        let refused = judge.notches_in_a_cycle(path, text);
        let Some((_, structure, value)) = now.notches.iter().find(|(item, ..)| refused.contains(item)) else { continue };
        if before.is_some_and(|(before, was)| !was.notches.is_empty() && !judge.notches_in_a_cycle(path, before).is_empty()) {
            continue;
        }
        return Err(EditError::new(
            "wire.cycle",
            format!(
                "`{}` enters `{}`, and would depend on what it gives: a value comes back only through a carry (spec 6.2)",
                cut_text(value),
                cut_text(structure)
            ),
        ));
    }
    Ok(edited)
}

/// A text without its `layout`, on which the rest does not depend.
fn program(text: &str) -> &str {
    text.split_once("\nlayout {").map_or(text, |(program, _)| program)
}

/// The function that a text holds, with the orders of its bodies and its names.
struct Text {
    function: Function,
    orders: BodyOrders,
    names: Interner,
    /// Each notch that its `layout` places, by the id of its entry, with its structure, as a command names it, and its value.
    notches: Vec<(Id, String, String)>,
}

impl Text {
    /// None when the text holds no function or does not read, which is not to be said here.
    fn read(text: &str, limits: &Limits) -> Option<Text> {
        let mut names = Interner::new();
        let file = read(text.as_bytes(), &mut names, limits).file?;
        let Decl::Function(function) = file.decl else { return None };
        let orders = canonical_orders(&function.body, &function.signature, &names);
        let items = file.layout.iter().flat_map(|layout| &layout.items);
        let notches = items
            .filter_map(|item| match &item.kind {
                LayoutKind::Notch { node, value, .. } => {
                    let label = if node.is_label { "#" } else { "" };
                    Some((item.id, format!("{label}{}", names.resolve(node.name)), names.resolve(*value).to_owned()))
                }
                _ => None,
            })
            .collect();
        Some(Text { function, orders, names, notches })
    }

    /// Whether it places each notch that `other` places.
    fn places_all_of(&self, other: &Text) -> bool {
        let placed: HashSet<(&str, &str)> = self.notches.iter().map(|(_, structure, value)| (structure.as_str(), value.as_str())).collect();
        other.notches.iter().all(|(_, structure, value)| placed.contains(&(structure.as_str(), value.as_str())))
    }

    /// The first line of a cycle, as a message names it; none when there is no cycle.
    fn waiting(&self) -> Option<String> {
        let line = self.orders.cycle(&self.function.body)?;
        let shown = |name| crate::cut(self.names.resolve(name));
        let label = || line.label.map(|label| format!("`#{}`", shown(label.name)));
        Some(scope::line_name(line).map(|name| format!("`{}`", shown(name))).or_else(label).unwrap_or_else(|| "a line".to_owned()))
    }
}
