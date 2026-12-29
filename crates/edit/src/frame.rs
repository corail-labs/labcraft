//! The frame that `inside` and `arm` name (commands.md 6.7): the body of the function, the body of a loop, or an arm of a
//! `match`, a `handle` or an `events`, named by its patterns as the text writes them (`_`, not `other`), or by its source.

use labcraft_graph::{Arm, Pattern, Rhs, StatementKind};

use crate::EditError;
use crate::model::Edit;
use crate::refs::{self, NodeName};
use crate::scope::{self, BodyPath, Loc};

/// Where a command puts what it adds: `inside` a structure, in its `arm`; the body of the function when neither is given.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Within {
    pub inside: Option<String>,
    pub arm: Option<String>,
}

/// The body that `within` names, its parameters named `inside` and `arm` (or `inside_arm`) in the messages.
pub(crate) fn target(edit: &Edit, within: &Within, inside_param: &'static str, arm_param: &'static str) -> Result<BodyPath, EditError> {
    let Some(inside) = within.inside.as_deref() else {
        if within.arm.is_some() {
            return Err(EditError::invalid(arm_param, format!("`{arm_param}` names an arm of the structure that `{inside_param}` names")));
        }
        return Ok(Vec::new());
    };
    let function = edit.body_function()?;
    let name = NodeName::parse(inside.trim());
    if name.text.is_empty() {
        return Err(EditError::invalid(inside_param, "a structure is named as a node: its label (`#for_node`), the name of its line, or `@N`"));
    }
    let loc = refs::node(edit, function, &name, inside_param)?;
    let sub = sub_of(edit, &loc, &name.shown(), within.arm.as_deref(), inside_param, arm_param)?;
    Ok(loc.sub(sub))
}

/// The index of the body of the structure at `loc` that `arm` names: an arm by its patterns (the first by default), or
/// the body of a loop, which has no arm.
pub(crate) fn sub_of(
    edit: &Edit,
    loc: &Loc,
    shown: &str,
    arm: Option<&str>,
    inside_param: &'static str,
    arm_param: &'static str,
) -> Result<usize, EditError> {
    let function = edit.body_function()?;
    let statement = scope::statement(function, loc).ok_or_else(|| EditError::internal("a node named went away"))?;
    let StatementKind::Binding { value, .. } = &statement.kind else { return Err(not_a_structure(inside_param, shown)) };
    match value {
        Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => match arm {
            None => Ok(0),
            Some(text) => arm_index(edit, value.arms(), text).ok_or_else(|| {
                EditError::new("edit.unknown", format!("`{shown}` has no arm `{}`", crate::cut(text)))
                    .of(arm_param)
                    .expecting(arm_names(edit, value.arms()))
            }),
        },
        Rhs::For(_) | Rhs::Loop(_) => match arm {
            None => Ok(0),
            Some(_) => Err(EditError::invalid(arm_param, format!("`{shown}` is a loop: it has one body and no arm"))),
        },
        Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => Err(not_a_structure(inside_param, shown)),
    }
}

pub(crate) fn not_a_structure(parameter: &'static str, shown: &str) -> EditError {
    EditError::invalid(parameter, format!("`{shown}` is not a structure: a `match`, a `handle`, an `events`, a `for` or a `loop`"))
}

/// The patterns of each arm, as the text writes them and `arm` names them (`1, 3..=5`, `io.timeout(err)`); the source of an arm
/// of an `events` (`voltage(x)`, `timeout 1 s`).
pub(crate) fn arm_names(edit: &Edit, arms: &[Arm]) -> Vec<String> {
    arms.iter()
        .map(|arm| arm.patterns().map(|pattern| labcraft_format::write_pattern(pattern, &edit.names, usize::MAX)).collect::<Vec<_>>().join(", "))
        .collect()
}

/// The arm that `text` names by its patterns. Spaces do not count, so `1,3..=5` names `1, 3..=5`. An arm of an `events` is
/// also named by the name of its source alone, `voltage` for `voltage(x)`, or `timeout` (commands.md 9.2).
pub(crate) fn arm_index(edit: &Edit, arms: &[Arm], text: &str) -> Option<usize> {
    let bare = |text: &str| text.chars().filter(|letter| !letter.is_whitespace()).collect::<String>();
    let wanted = bare(text);
    // As written first: an element or a notifier named `timeout`, `timeout => …`, is a source, not the `timeout` arm.
    let source = if wanted == "timeout" { Source::Timeout } else { Source::Named(wanted.clone()) };
    arm_names(edit, arms)
        .iter()
        .position(|name| bare(name) == wanted)
        .or_else(|| arms.iter().position(|arm| source_of(&edit.names, arm).as_ref() == Some(&source)))
}

/// What an arm of an `events` hears: a source by its name (`voltage` for `voltage(x)`), or the time of its `timeout` arm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Named(String),
    Timeout,
}

/// The source of an arm of an `events`; none for an arm of a `match` or a `handle`.
pub(crate) fn source_of(names: &labcraft_types::Interner, arm: &Arm) -> Option<Source> {
    if !arm.others.is_empty() {
        return None;
    }
    match &arm.pattern {
        Pattern::Source { source, .. } => Some(Source::Named(source.segments().map(|name| names.resolve(name)).collect::<Vec<_>>().join("."))),
        Pattern::Timeout { .. } => Some(Source::Timeout),
        _ => None,
    }
}
