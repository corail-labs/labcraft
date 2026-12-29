//! The values that reach a replaced input's node, and those that cross the edge of a structure, including second names (`b = a`, spec 5.1).

use std::collections::{BTreeSet, HashMap, HashSet};

use labcraft_graph::{Function, Operand, Rhs, StatementKind};
use labcraft_types::Name;

use crate::Judge;
use crate::bindings::{Bindings, statement_reads};
use crate::fragment::Index;
use crate::model::Edit;
use crate::scope::{self, BodyPath, Bound, Loc, Step, Value};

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
    let bindings = Bindings::of(scope::values(function));
    let wires = bindings.wires(function);

    let mut found = HashSet::new();
    // The wires read: an entry can name a wire by each of its names.
    let mut reached: HashSet<usize> = HashSet::new();
    for (depth, loc) in scope::all(function).into_iter().filter_map(|loc| Some((enclosing(&destinations, &loc)?, loc))) {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        // The inside ends of a loop reach the loop itself. Other nodes inside take a wire through its edge only
        // for values defined outside it; reading a local value elsewhere in the body does not reach the loop.
        let at_node = loc.body.len() == depth;
        let child = loc.body.len() == depth + 1;
        for read in statement_reads(edit, judge, statement, &loc) {
            let direct = at_node || (child && read.at_holder);
            if let Some(id) = bindings.read(read.name, &read.seen_in) {
                if direct || bindings.values.get(id).is_some_and(|v| v.seen_in.len() <= depth) {
                    reached.extend(wires.get(&id));
                }
            } else if direct {
                // A file being repaired may still name an unbound value.
                found.insert(read.name);
            }
        }
    }
    // A notch that `layout` places is reached whether or not something inside reads its value (spec 11).
    for notch in crate::notches::readers(edit, function) {
        if let Some(depth) = enclosing(&destinations, &notch.loc)
            && let Some(id) =
                bindings.read(notch.name, &notch.loc.body).filter(|id| bindings.values.get(*id).is_some_and(|value| value.seen_in.len() <= depth))
        {
            reached.extend(wires.get(&id));
        }
    }
    let of_a_wire_read = |id: usize| wires.get(&id).is_some_and(|wire| reached.contains(wire));
    found.extend(bindings.values.iter().enumerate().filter(|(id, _)| of_a_wire_read(*id)).map(|(_, value)| value.name));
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

/// The wires that cross the edge of each structure, by the name that the drawing gives them there ([`name_at_an_edge`]).
pub(super) type Crossings<'l> = HashMap<&'l Loc, HashMap<String, BTreeSet<usize>>>;

/// [`Crossings`] of the structures among `asked`. None when no line gives a value a second name or the value of a field: each value then crosses by
/// its own name. The judge is asked only of the calls inside these structures.
pub(super) fn crossings<'l>(
    edit: &Edit,
    judge: &dyn Judge,
    function: &Function,
    (bindings, wires): (&Bindings, &HashMap<usize, usize>),
    asked: &HashSet<&'l Loc>,
) -> Crossings<'l> {
    let mut found = Crossings::new();
    if bindings.values.iter().all(|value| read_by_its_line(edit, function, bindings, value).is_none()) {
        return found;
    }
    // The statements of one body come one after the other, and each body before those inside it.
    let mut body: BodyPath = Vec::new();
    // Of the structures around `body`, those asked about, each with the depth of its body that holds `body`, the outermost first.
    let mut around: Vec<(usize, &'l Loc)> = Vec::new();
    // What crosses edges in one way: a wire, by one name, from the depth where it is seen; and that of each value.
    let mut ways: HashMap<(String, usize, usize), usize> = HashMap::new();
    let mut way_of: HashMap<usize, usize> = HashMap::new();
    // An edge crossed already in one way is crossed no more, nor are those around it. So this has as many as the drawing has wires there.
    let mut crossed: HashSet<(usize, &'l Loc)> = HashSet::new();
    for loc in scope::all(function) {
        if loc.body != body {
            let shared = scope::common_depth(&loc.body, &body);
            around.retain(|(depth, _)| *depth <= shared);
            for depth in shared + 1..=loc.body.len() {
                let edge = loc.body.get(..depth).and_then(<[Step]>::split_last).map(|(step, outer)| Loc { body: outer.to_vec(), index: step.stmt });
                around.extend(edge.and_then(|edge| asked.get(&edge)).map(|edge| (depth, *edge)));
            }
            body.clone_from(&loc.body);
        }
        // What the bodies of a structure give is read in them, by its own statement.
        let own = asked.get(&loc).map(|edge| (loc.body.len() + 1, *edge));
        if around.is_empty() && own.is_none() {
            continue;
        }
        let Some(statement) = scope::statement(function, &loc) else { continue };
        for read in statement_reads(edit, judge, statement, &loc) {
            let Some(id) = bindings.read(read.name, &read.seen_in) else { continue };
            let (Some(value), Some(&wire)) = (bindings.values.get(id), wires.get(&id)) else { continue };
            let seen = value.seen_in.len();
            let way = *way_of.entry(id).or_insert_with(|| {
                let next = ways.len();
                *ways.entry((name_at_an_edge(edit, function, bindings, value), wire, seen)).or_insert(next)
            });
            for &(depth, edge) in own.iter().chain(around.iter().rev()) {
                if depth > read.seen_in.len() {
                    continue;
                }
                if depth <= seen || !crossed.insert((way, edge)) {
                    break;
                }
                found.entry(edge).or_default().entry(name_at_an_edge(edit, function, bindings, value)).or_default().insert(wire);
            }
        }
    }
    found
}

/// The name by which the drawing names a value where it crosses an edge: what the line that binds it reads, `x` for `h = x` and `step.low` for
/// `k = step.low`, or else its own. In the frame around the structure, another value can have that name (R-3).
fn name_at_an_edge(edit: &Edit, function: &Function, bindings: &Bindings, value: &Value) -> String {
    read_by_its_line(edit, function, bindings, value).unwrap_or_else(|| edit.text(value.name).to_owned())
}

/// The value that the line of `value` reads when it draws no node, with the fields that it takes of it.
fn read_by_its_line(edit: &Edit, function: &Function, bindings: &Bindings, value: &Value) -> Option<String> {
    let Bound::Line(loc, _) = &value.bound else { return None };
    let StatementKind::Binding { value: Rhs::Operand(Operand::Path(path)), .. } = &scope::statement(function, loc)?.kind else { return None };
    bindings.read(path.first, &loc.body)?;
    Some(path.segments().map(|name| edit.text(name)).collect::<Vec<_>>().join("."))
}
