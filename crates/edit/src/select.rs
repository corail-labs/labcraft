//! What the selection of the window names (`view.select`): nodes, wires and terminals of the frame, and the elements of the panel, named as an editing
//! command names them (commands.md 9.2). Nothing is changed: a wire is found as `wire.disconnect` finds it, by the same
//! function, so that what can be selected and what can be unwired never differ.

use labcraft_graph::Function;
use labcraft_types::{Limits, WireName};

use crate::model::Edit;
use crate::refs::{NodeName, nearest, node};
use crate::{EditError, Files, Judge, wire};

/// The names of a selection, each list as the command gives it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Named<'a> {
    pub nodes: &'a [String],
    /// Each by its name, with the arm of a `yield` that the name alone does not tell apart (commands.md 9.2).
    pub wires: &'a [WireName],
    pub terminals: &'a [String],
    /// The elements of the panel (spec 10).
    pub elements: &'a [String],
}

/// Whether these names name what the function of `path` has, as an editing command names them (commands.md 9.2):
/// for the selection of the window (`view.select`). The first one that names nothing is `edit.unknown` (with the nearest
/// names in `expected`) or `edit.ambiguous`, its parameter `nodes`, `wires`, `terminals` or `elements`; a name of the wrong form is
/// `params.invalid`. Gives back the wires as the drawing names them: the arm as the text writes its patterns, and none
/// when the name alone finds the wire.
pub fn selectable(files: &Files, path: &str, named: &Named<'_>, judge: &dyn Judge, limits: &Limits) -> Result<Vec<WireName>, EditError> {
    let Some(text) = files.get(path) else {
        return Err(EditError::new("path.not_found", format!("`{path}` is not a file of the project")).of("file"));
    };
    let Named { nodes, wires, terminals, elements } = *named;
    let edit = Edit::read(path, text, limits)?;
    let function = edit.body_function()?;
    for name in nodes {
        let parsed = NodeName::parse(name.trim());
        if parsed.text.is_empty() {
            return Err(EditError::invalid("nodes", "a node is named by its label (`#close`) or the name of its line"));
        }
        node(&edit, function, &parsed, "nodes")?;
    }
    let mut written = Vec::with_capacity(wires.len());
    for name in wires {
        let found = wire::find_in_arm(&edit, judge, function, &name.wire, name.arm.as_deref()).map_err(|error| match error.parameter {
            Some(_) => error.of("wires"),
            None => error,
        })?;
        let arm = match &name.arm {
            Some(arm) if wire::find(&edit, judge, function, &name.wire).ok() != Some(found) => {
                Some(wire::arm_written(&edit, function, &name.wire, arm).unwrap_or_else(|| arm.clone()))
            }
            _ => None,
        };
        written.push(WireName { wire: name.wire.clone(), arm });
    }
    for name in terminals {
        terminal(&edit, function, name)?;
    }
    for name in elements {
        crate::panel::exists(&edit, name)?;
    }
    Ok(written)
}

/// `input x` or `output x`, a terminal of the frame of the function.
pub(crate) fn terminal(edit: &Edit, function: &Function, name: &str) -> Result<(), EditError> {
    let text = name.trim();
    let (side, rest) = match (text.strip_prefix("input "), text.strip_prefix("output ")) {
        (Some(rest), _) => ("input", rest.trim()),
        (None, Some(rest)) => ("output", rest.trim()),
        (None, None) => return Err(EditError::invalid("terminals", format!("`{text}` names no terminal: it is `input x` or `output x`"))),
    };
    if rest.is_empty() || rest.contains(char::is_whitespace) {
        return Err(EditError::invalid("terminals", format!("`{text}` names no terminal: it is `input x` or `output x`")));
    }
    let signature = &function.signature;
    let found = match side {
        "input" => signature.params.iter().any(|param| edit.text(param.name) == rest),
        _ => signature.outputs.iter().any(|output| edit.text(output.name) == rest),
    };
    if found {
        return Ok(());
    }
    let known: Vec<String> = signature
        .params
        .iter()
        .map(|param| format!("input {}", edit.text(param.name)))
        .chain(signature.outputs.iter().map(|output| format!("output {}", edit.text(output.name))))
        .collect();
    let shown = format!("{side} {rest}");
    Err(EditError::new("edit.unknown", format!("the function has no terminal `{shown}`")).of("terminals").expecting(nearest(&shown, &known)))
}
