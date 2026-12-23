//! The values that reach a replaced input's node, including second names (`b = a`, spec 5.1).

use std::collections::{HashMap, HashSet};

use labcraft_graph::{Arg, Function, Operand, OrderRef, Rhs, StatementKind, Target};
use labcraft_types::Name;

use crate::Judge;
use crate::constant::{names_an_element, parameter_places};
use crate::delete::{Reader, sources};
use crate::fragment::Index;
use crate::model::Edit;
use crate::places::{Slot, args, operand, slots};
use crate::scope::{self, Bound, Loc, Step};

/// All names of the wires reaching a destination with the layout name of `node`. The index in `values` identifies
/// a binding: a second name in an arm can hide one of the same spelling in the outer body. Layout can name either
/// end of a chain of aliases.
pub(super) fn of(edit: &Edit, judge: &dyn Judge, function: &Function, index: &Index, node: &Loc) -> HashSet<Name> {
    let name_of = |at: &Loc| scope::statement(function, at).and_then(crate::wire::statement_node);
    let name = name_of(node);
    let nodes = name.and_then(|(name, label)| index.get(&(label, name))).map(Vec::as_slice).unwrap_or(std::slice::from_ref(node));
    let mut destinations: HashMap<&[Step], HashSet<usize>> = HashMap::new();
    for loc in nodes.iter().filter(|loc| name_of(loc) == name) {
        destinations.entry(&loc.body).or_default().insert(loc.index);
    }
    let values = scope::values(function);
    let mut bodies: HashMap<&[Step], HashMap<Name, usize>> = HashMap::new();
    for (id, value) in values.iter().enumerate() {
        // Inputs come first: when the same name is an output as well, a read in the body reads the input (R-2).
        bodies.entry(&value.seen_in).or_default().entry(value.name).or_insert(id);
    }
    let binding = |name: Name, frame: &[Step]| (0..=frame.len()).rev().find_map(|depth| bodies.get(frame.get(..depth)?)?.get(&name).copied());

    let mut aliases: HashMap<usize, Vec<usize>> = HashMap::new();
    for (id, value) in values.iter().enumerate() {
        let Bound::Line(loc, _) = &value.bound else { continue };
        let Some(statement) = scope::statement(function, loc) else { continue };
        if let StatementKind::Binding { targets, value: Rhs::Operand(Operand::Path(path)) } = &statement.kind
            && matches!(targets.as_ref(), [Target::Name(..)])
            && path.rest.is_empty()
            && let Some(source) = binding(path.first, &loc.body)
        {
            aliases.entry(id).or_default().push(source);
            aliases.entry(source).or_default().push(id);
        }
    }

    let mut found = HashSet::new();
    let mut pending = Vec::new();
    let locations: Vec<_> = scope::all(function).into_iter().filter_map(|loc| Some((enclosing(&destinations, &loc)?, loc))).collect();
    let non_values = parameter_places(edit, judge, function, locations.iter().map(|(_, loc)| loc), |input| input.literal.is_some() || input.element);
    for (depth, loc) in locations {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        // The inside ends of a loop reach the loop itself. Other nodes inside take a wire through its edge only
        // for values defined outside it; reading a local value elsewhere in the body does not reach the loop.
        let at_node = loc.body.len() == depth;
        let child = loc.body.len() == depth + 1;
        let next = matches!(&statement.kind, StatementKind::Binding { targets, value: Rhs::Operand(_) }
            if matches!(targets.as_ref(), [Target::Next(..)]));
        let mut read = |name: Name, frame: &[Step], direct: bool| {
            if let Some(id) = binding(name, frame) {
                if direct || values.get(id).is_some_and(|v| v.seen_in.len() <= depth) {
                    pending.push(id);
                }
            } else if direct {
                // A file being repaired may still name an unbound value.
                found.insert(name);
            }
        };
        for (slot, frame) in slots(statement, &loc) {
            let direct = at_node || (child && (matches!(slot, Slot::Collect | Slot::Until) || (next && slot == Slot::Value)));
            if !non_values.contains(&(loc.clone(), slot))
                && let Some(value) = operand(statement, slot)
            {
                let mut names = Vec::new();
                crate::wire::names_in(value, &mut names);
                for name in names {
                    read(name, &frame, direct);
                }
            }
        }
        for arg in args(statement).into_iter().flatten() {
            if let Arg::After { refs, .. } = arg {
                for reference in refs {
                    if let OrderRef::Value(Operand::Path(path)) = reference {
                        read(path.first, &loc.body, at_node);
                    }
                }
            }
        }
        for (arm, name) in sources(statement) {
            if !names_an_element(edit, judge, function, &Reader::Source(loc.clone(), arm)) {
                read(name, &loc.body, at_node);
            }
        }
    }
    let mut seen = HashSet::new();
    while let Some(id) = pending.pop() {
        if seen.insert(id)
            && let Some(value) = values.get(id)
        {
            found.insert(value.name);
            if let Some(others) = aliases.get(&id) {
                pending.extend(others);
            }
        }
    }
    found
}

/// The depth of the nearest destination containing this statement, including the statement itself.
fn enclosing(destinations: &HashMap<&[Step], HashSet<usize>>, loc: &Loc) -> Option<usize> {
    let (mut body, mut index) = (loc.body.as_slice(), loc.index);
    loop {
        if destinations.get(body).is_some_and(|nodes| nodes.contains(&index)) {
            return Some(body.len());
        }
        let (step, outer) = body.split_last()?;
        (body, index) = (outer, step.stmt);
    }
}
