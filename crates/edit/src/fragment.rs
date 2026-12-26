//! `fragment.copy` and `fragment.paste` (commands.md 6.7, visual notation 2.6): nodes as the text of a function
//! `clipboard`, in canonical form, and the body of such a text put into a frame. The text is a file of the language, so
//! that an agent, a text editor or a message reads it; what the selection reads from outside it is left out, or gets a
//! hole (9.1), and what the fragment names that the function has already gets a suffix (N-14).
//!
//! Each runs in a time near linear in the size of the function: the nodes, and those that the entries of `layout` name, are found
//! through one index of the lines, the wires that end at an output through one table of the values ([`OutputWires`]), and the renames
//! of a paste are one pass.

use std::collections::{BTreeSet, HashMap, HashSet};

use labcraft_format::{Lexer, NAMELESS, TokenKind, canonicalize, read};
use labcraft_graph::{
    Arg, Attached, Body, Decl, File, Function, Layout, LayoutItem, LayoutKind, NodeRef, Operand, OrderRef, Path, PathAt, Rhs, Signature, Statement,
    StatementKind, Target, TerminalRef, Use,
};
use labcraft_types::{Name, Report};

use crate::add::{add_use, coordinate, in_range};
use crate::bindings::OutputWires;
use crate::delete::{label_readers, readers, take_out};
use crate::layout::{Designation, Look, node_item, point_of, shown, value_of};
use crate::model::Edit;
use crate::names::{fresh, fresh_copy, taken};
use crate::places::{Slot, args, args_mut, bracket_name, operand, operand_mut, slots, value_places, value_slots};
use crate::refs::{NodeName, is_node_line, node};
use crate::scope::{self, BodyPath, Bound, Loc, Step, Value};
use crate::{EditError, Edited, Judge, MAX_COORDINATE, OwnLibrary, Point, Renamed};

/// The largest text of a fragment, copied or pasted *(proposed)*: above it, `file.too_large`, never cut.
pub const MAX_FRAGMENT: usize = 4 << 20;

/// The name of the function of a copied text.
const CLIPBOARD: &str = "clipboard";

fn too_large(parameter: &'static str) -> EditError {
    EditError::new("file.too_large", format!("the text of the fragment is over the limit of {MAX_FRAGMENT} bytes")).of(parameter)
}

/// The statements of a function by their label, or by the name of their line, each with every statement that bears it. A `collect`
/// or an `until` is no node.
pub(crate) type Index = HashMap<(bool, Name), Vec<Loc>>;

pub(crate) fn index(function: &Function) -> Index {
    let mut found: Index = HashMap::new();
    for loc in scope::all(function) {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        if let Some(label) = statement.label {
            found.entry((true, label.name)).or_default().push(loc.clone());
        }
        if is_node_line(statement)
            && let Some(name) = scope::line_name(statement)
        {
            found.entry((false, name)).or_default().push(loc);
        }
    }
    found
}

/// `index` as the entries of `layout` read it (spec 11): of several lines of one name, a line that only gives a new name or that has
/// a label leaves the name to the others, as [`crate::refs::designates`] says. A command that is given that name reads `index`,
/// where it names several lines.
pub(crate) fn entry_index(function: &Function, index: &Index) -> Index {
    let values = scope::value_names(function);
    let mut found = index.clone();
    for ((is_label, _), locs) in found.iter_mut().filter(|(_, locs)| locs.len() > 1) {
        let keeps = |line: &Statement| (*is_label || line.label.is_none()) && !scope::only_names(line, &values);
        locs.retain(|loc| scope::statement(function, loc).is_some_and(keeps));
    }
    found
}

/// The names that the lines of several nodes have, those with a label included. A line that only gives a new name is no node.
pub(crate) fn names_of_several(function: &Function) -> HashSet<Name> {
    let values = scope::value_names(function);
    let is_node = |loc: &&Loc| scope::statement(function, loc).is_some_and(|line| !scope::only_names(line, &values));
    let several = |((is_label, name), locs): ((bool, Name), Vec<Loc>)| (!is_label && locs.iter().filter(is_node).count() > 1).then_some(name);
    index(function).into_iter().filter_map(several).collect()
}

/// The one statement that `node` names in an index, if it names one.
pub(crate) fn named_by<'i>(index: &'i Index, node: &NodeRef) -> Option<&'i Loc> {
    match index.get(&(node.is_label, node.name)).map(Vec::as_slice) {
        Some([one]) => Some(one),
        _ => None,
    }
}

/// The node where the `wire` entry `from -> to` ends, through `index` and its [`entry_index`]. Of several lines of the name of `to`,
/// none when the entry ends at the output of the function that has that name, not at the node ([`OutputWires::takes`]).
pub(crate) fn end_of<'i>(outputs: &OutputWires<'_>, index: &'i Index, entries: &'i Index, from: &TerminalRef, to: &TerminalRef) -> Option<&'i Loc> {
    named_by(index, &to.node).or_else(|| named_by(entries, &to.node).filter(|loc| !outputs.takes(from, to, Some(*loc))))
}

/// How the `layout` section names the node at `loc`, as `layout::designation` does, through the index; through an [`entry_index`],
/// also by a name that other lines leave to the node.
pub(crate) fn designated(index: &Index, function: &Function, loc: &Loc) -> Option<Designation> {
    let statement = scope::statement(function, loc)?;
    if let Some(label) = statement.label {
        return Some(Designation { is_label: true, name: label.name });
    }
    let name = scope::line_name(statement)?;
    matches!(index.get(&(false, name)).map(Vec::as_slice), Some([one]) if one == loc).then_some(Designation { is_label: false, name })
}

/// The `frame … size` entry of a structure of the fragment.
fn frame_item(edit: &mut Edit, named: Designation, size: Point) -> LayoutItem {
    let node = NodeRef { id: edit.id(), is_label: named.is_label, name: named.name };
    let size = labcraft_graph::Point { id: edit.id(), x: coordinate(edit, size.x), y: coordinate(edit, size.y) };
    LayoutItem { id: edit.id(), comments: Attached::default(), kind: LayoutKind::Frame { node: Some(node), size } }
}

/// A point of `layout` moved by `[dx, dy]`, within the bounds of a coordinate or `params.invalid` of `parameter`; one that
/// is not an integer stays as written (`LC5005`).
fn shifted(edit: &mut Edit, point: &mut labcraft_graph::Point, by: Point, parameter: &'static str) -> Result<(), EditError> {
    let (Some(x), Some(y)) = (value_of(edit, &point.x), value_of(edit, &point.y)) else { return Ok(()) };
    let (x, y) = (x.saturating_add(by.x), y.saturating_add(by.y));
    in_range(Point { x, y }, parameter)?;
    point.x = coordinate(edit, x);
    point.y = coordinate(edit, y);
    Ok(())
}

/// The points of a wire of `layout`, with the end of an open one, moved by `by`; nothing of another entry.
pub(crate) fn shift_wire(edit: &mut Edit, kind: &mut LayoutKind, by: Point, parameter: &'static str) -> Result<(), EditError> {
    let (via, end) = match kind {
        LayoutKind::Wire { via, .. } => (via, None),
        LayoutKind::OpenWire { via, at, .. } => (via, Some(at)),
        _ => return Ok(()),
    };
    for point in via.iter_mut().chain(end) {
        shifted(edit, point, by, parameter)?;
    }
    Ok(())
}

/// The libraries that a text calls or names: each name of the text followed by `.`. A string or a comment holds no name.
fn named_before_dot(edit: &Edit, text: &str) -> HashSet<Name> {
    let mut names = edit.names.clone();
    let mut report = Report::for_limits(edit.limits());
    let mut found = HashSet::new();
    let mut previous: Option<Name> = None;
    for token in Lexer::new(text, &mut names, &mut report) {
        let Ok(token) = token else { break };
        match token.kind {
            TokenKind::Dot => {
                if let Some(name) = previous {
                    found.insert(name);
                }
                previous = None;
            }
            TokenKind::Name(name) => previous = Some(name),
            _ => previous = None,
        }
    }
    found
}

/// The name by which the code calls a library that a `use` line brings: its last segment.
fn used_as(used: &Use) -> Name {
    used.path.rest.last().copied().unwrap_or(used.path.first)
}

/// The `use` lines of `uses` whose library the text of the file of `edit` names.
pub(crate) fn needed(edit: &Edit, uses: &[Use]) -> Result<Vec<Use>, EditError> {
    let named = named_before_dot(edit, &edit.render()?);
    Ok(uses.iter().filter(|used| named.contains(&used_as(used))).cloned().collect())
}

/// The names that an operand reads: each value, the first segment of a path (`step` in `step.low`), `[x]`. With `bare`,
/// only a name alone, as a value is read (`x`, not the `Verdict` of `Verdict.Pass`).
pub(crate) fn read_names(operand: &Operand, bare: bool, found: &mut Vec<Name>) {
    match operand {
        Operand::Path(path) if !bare || path.rest.is_empty() => found.push(path.first),
        Operand::Bracket(_, unit) if !bare => found.extend(bracket_name(unit)),
        Operand::Array(_, values) => values.iter().for_each(|value| read_names(value, bare, found)),
        Operand::Path(_) | Operand::Bracket(..) => {}
        Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => {}
    }
}

/// Every name that the function reads, in the operands at the slots that `places` gives of a statement and in its `after:`,
/// and every label that an `after:` waits for, each once, in the order of the text.
fn reads_of(function: &Function, bare: bool, places: impl Fn(&Statement, &Loc) -> Vec<(Slot, BodyPath)>) -> (Vec<Name>, Vec<Name>) {
    let (mut values, mut labels) = (Vec::new(), Vec::new());
    for loc in scope::all(function) {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        for (slot, _) in places(statement, &loc) {
            if let Some(read) = operand(statement, slot) {
                read_names(read, bare, &mut values);
            }
        }
        for arg in args(statement).unwrap_or_default() {
            let Arg::After { refs, .. } = arg else { continue };
            for reference in refs {
                match reference {
                    OrderRef::Value(read) => read_names(read, bare, &mut values),
                    OrderRef::Label(label) => labels.push(label.name),
                }
            }
        }
    }
    once(&mut values);
    once(&mut labels);
    (values, labels)
}

/// The nodes that `nodes` names, each once, through the index: by its label or the name of its line; `@N`, a name that
/// names no node or several, as `refs::node` judges it, which says why.
fn resolve(edit: &Edit, nodes_of: &Index, nodes: &[String]) -> Result<Vec<Loc>, EditError> {
    let function = edit.body_function()?;
    let mut found: Vec<Loc> = Vec::with_capacity(nodes.len());
    let mut seen = HashSet::new();
    for text in nodes {
        let parsed = NodeName::parse(text.trim());
        if parsed.text.is_empty() {
            return Err(EditError::invalid("nodes", "a node is named by its label (`#close`), the name of its line, or `@N`"));
        }
        let one = match (parsed.line, edit.names.find(&parsed.text)) {
            (None, Some(name)) => match nodes_of.get(&(parsed.is_label, name)).map(Vec::as_slice) {
                Some([one]) => Some(one.clone()),
                _ => None,
            },
            _ => None,
        };
        let loc = match one {
            Some(loc) => loc,
            None => node(edit, function, &parsed, "nodes")?,
        };
        if seen.insert(loc.clone()) {
            found.push(loc);
        }
    }
    Ok(found)
}

/// Whether a line belongs only in the body of a loop: `next x = …`, `collect`, `until`.
pub(crate) fn loop_only(statement: &labcraft_graph::Statement) -> bool {
    match &statement.kind {
        StatementKind::Gather(_, _) | StatementKind::Until(_) => true,
        StatementKind::Binding { targets, .. } => targets.iter().any(|target| matches!(target, Target::Next(..))),
        StatementKind::Call(_) => false,
    }
}

/// `fragment.copy`: the text of the function `clipboard` that holds the nodes named, and what they hold.
pub(crate) fn copy(edit: &Edit, judge: &dyn Judge, nodes: &[String]) -> Result<String, EditError> {
    let Clipped { mut clip, outside, waited, items, .. } = clip(edit, judge, nodes, "copied")?;
    // What the selection reads from outside: left out, or a hole (9.1). A value that a node outside reads is no output.
    take_out_all(&mut clip, judge, outside, waited)?;
    set_layout(&mut clip, items);
    // The `use` lines that it needs: those of the file whose library the text names.
    clip.file.uses = needed(&clip, &edit.file.uses)?;
    if let Some(own) = judge.shipped_library(&edit.path)
        && qualify(&mut clip, edit, &own)
    {
        add_use(&mut clip, &own.name);
    }
    let text = clip.render()?;
    if text.len() > MAX_FRAGMENT {
        return Err(too_large("nodes"));
    }
    Ok(text)
}

/// Names what `own`, the library of `edit`, declares by the name of that library, in the nodes `clip` copied from it: `write`
/// is `visa.write` elsewhere. A name that is a value of the function, or one of its generic variables, is left as it is.
/// Whether the nodes then name that library, so that they need its `use`.
fn qualify(clip: &mut Edit, edit: &Edit, own: &OwnLibrary) -> bool {
    let (values, generics) = (crate::whole::values_of(&edit.file), crate::whole::generics_of(&edit.file));
    let library: Vec<Name> = own.name.split('.').map(|name| clip.intern(name)).collect();
    let declares: HashSet<Name> = own.declares.iter().map(|name| clip.intern(name)).collect();
    let Some((&first, rest)) = library.split_first() else { return false };
    // A library inside it, which has its own `use`: `tool.sub.h` does not name `tool`.
    let inside: Vec<Vec<Name>> =
        edit.file.uses.iter().map(|used| used.path.segments().collect()).filter(|used: &Vec<Name>| used.len() > library.len()).collect();
    let mut needs_it = false;
    clip.file.paths_mut(None, &mut |at, path: &mut Path| {
        let names_it = declares.contains(&path.first)
            && match at {
                PathAt::Callee | PathAt::Struct | PathAt::Variant => true,
                PathAt::Type => !generics.contains(&path.first),
                PathAt::Operand => !values.contains(&path.first),
                PathAt::Use | PathAt::Category | PathAt::Source => false,
            };
        if names_it {
            path.rest = rest.iter().copied().chain(path.segments()).collect();
            path.first = first;
        }
        // A category of its errors is written with its name already (`scpi.instrument_error`).
        let segments: Vec<Name> = path.segments().collect();
        needs_it |= names_it || (segments.starts_with(&library) && !inside.iter().any(|used| segments.starts_with(used)));
    });
    needs_it
}

/// Nodes of one frame as a function of their own, `clipboard`, which `fragment.copy` and `function.extract` (commands.md
/// 9.8) make: its body, what it reads from outside, and its `layout` entries, not in it yet.
pub(crate) struct Clipped {
    /// The function, its signature empty, with no `use` line and no `layout`.
    pub clip: Edit,
    /// The statements selected, in the order of the text.
    pub outer: Vec<Loc>,
    /// Those and every statement they hold.
    pub held: HashSet<Loc>,
    /// The values that the nodes read and that are bound outside them, an input of the function included, each once, in
    /// the order of the text where they are first read.
    pub outside: Vec<Name>,
    /// The same, with the inputs of the function that a node selected reads and binds again as an output of their name
    /// (R-2): what enters a function made of the nodes (commands.md 9.8).
    pub entering: Vec<Name>,
    /// The labels outside that an `after:` of the nodes waits for.
    pub waited: Vec<Name>,
    /// Its `layout` entries: a `node … at` for each node that has a name, and the routes of the wires between them; each
    /// with whether it is counted from `origin`, the top-left corner of the selection, in its frame.
    pub items: Vec<(LayoutItem, bool)>,
    pub origin: Point,
    /// Whether the drawing placed a node of the selection: `origin` is then where it was.
    pub drawn: bool,
}

/// The nodes that `nodes` names, in one frame, as a function `clipboard`. `verb` says what is done to them in a message.
pub(crate) fn clip(edit: &Edit, judge: &dyn Judge, nodes: &[String], verb: &str) -> Result<Clipped, EditError> {
    let function = edit.body_function()?;
    let nodes_of = index(function);
    let mut outer = resolve(edit, &nodes_of, nodes)?;
    outer.sort();
    let Some(body_path) = outer.first().map(|first| first.body.clone()) else {
        return Err(EditError::invalid("nodes", "`nodes` names at least one node"));
    };
    if outer.iter().any(|loc| loc.body != body_path) {
        return Err(EditError::invalid("nodes", format!("the nodes {verb} are in one frame: the body of the function, of a loop, or an arm")));
    }
    let frame = body_path.len();
    if outer.iter().filter_map(|loc| scope::statement(function, loc)).any(loop_only) {
        return Err(EditError::invalid(
            "nodes",
            format!("a `next`, a `collect` or an `until` stays in its loop: the nodes {verb} make the body of a function, which holds none (R-6)"),
        ));
    }
    // Each selected statement by its index in its body, with its place in the function `clipboard`.
    let position: HashMap<usize, usize> = outer.iter().enumerate().map(|(at, loc)| (loc.index, at)).collect();
    // The statement of the selection that holds `loc`, or is it, by its index.
    let selected_of = |loc: &Loc| -> Option<usize> {
        if !loc.body.starts_with(&body_path) {
            return None;
        }
        let index = if loc.body.len() == frame { loc.index } else { loc.body.get(frame)?.stmt };
        position.contains_key(&index).then_some(index)
    };
    let held: HashSet<Loc> = scope::all(function).into_iter().filter(|loc| selected_of(loc).is_some()).collect();

    let values = scope::values(function);
    let bound_inside: HashSet<Name> = values
        .iter()
        .filter(|value| match &value.bound {
            Bound::Line(loc, _) | Bound::Head(loc, _) => held.contains(loc),
            Bound::Input => false,
        })
        .map(|value| value.name)
        .collect();
    let labels_inside: HashSet<Name> = scope::labels(function).into_iter().filter(|(_, loc)| held.contains(loc)).map(|(label, _)| label).collect();

    let entries_of = entry_index(function, &nodes_of);
    let outputs = OutputWires::of(edit, judge, function, edit.file.layout.iter().flat_map(|layout| &layout.items));
    // The entries of `layout` of what is copied, each read once: the place and the view of a node, the route of a wire
    // between the nodes selected or inside what they hold (an order wire from a label too), with whether it is in the
    // frame of the selection.
    let mut entries: HashMap<Loc, (Option<Point>, Look)> = HashMap::new();
    let owned = crate::open::owners(edit, function);
    let mut sizes: HashMap<Loc, Point> = HashMap::new();
    let mut wires: Vec<(LayoutItem, bool)> = Vec::new();
    for item in edit.file.layout.iter().flat_map(|layout| &layout.items) {
        match &item.kind {
            LayoutKind::Frame { node: None, .. } | LayoutKind::Terminal { .. } | LayoutKind::Element { .. } | LayoutKind::Container { .. } => {}
            LayoutKind::Frame { node: Some(node), size } => {
                let Some(loc) = named_by(&entries_of, node).filter(|loc| held.contains(*loc)) else { continue };
                if let (Some(x), Some(y)) = (value_of(edit, &size.x), value_of(edit, &size.y)) {
                    sizes.insert(loc.clone(), Point { x, y });
                }
            }
            LayoutKind::Node { node, at, size, view } => {
                let Some(loc) = named_by(&entries_of, node).filter(|loc| held.contains(*loc)) else { continue };
                let at = at.as_ref().and_then(|point| point_of(edit, point));
                let size = size.as_ref().and_then(|size| point_of(edit, size));
                entries.insert(loc.clone(), (at, Look { size, view: *view }));
            }
            // An open wire goes with the node that gives its value, or that binds it for one of its bodies.
            LayoutKind::OpenWire { from, .. } => {
                let (loc, in_frame) = match owned.get(from).map(|value| &value.bound) {
                    Some(Bound::Line(loc, _)) => (loc, loc.body.len() == frame),
                    Some(Bound::Head(loc, _)) => (loc, false),
                    Some(Bound::Input) | None => continue,
                };
                if held.contains(loc) {
                    wires.push((item.clone(), in_frame));
                }
            }
            LayoutKind::Wire { from, to, .. } => {
                let Some(loc) = end_of(&outputs, &nodes_of, &entries_of, from, to).filter(|loc| held.contains(*loc)) else { continue };
                let source = if from.node.is_label { &labels_inside } else { &bound_inside };
                if source.contains(&from.node.name) {
                    wires.push((item.clone(), loc.body.len() == frame));
                }
            }
        }
    }

    // Where each node is, before anything moves: its entry, or where the drawing places it; none when it is not drawn.
    let free = held.iter().any(|loc| entries.get(loc).is_none_or(|(fixed, _)| fixed.is_none()));
    let drawn = if free { judge.places(&edit.path, &edit.original) } else { Vec::new() };
    let mut on_line: HashMap<u32, Vec<&crate::Place>> = HashMap::new();
    let mut by_name: HashMap<&str, &crate::Place> = HashMap::new();
    for place in &drawn {
        on_line.entry(place.line).or_default().push(place);
        by_name.entry(place.name.as_str()).or_insert(place);
    }
    let mut at: Vec<(Loc, Point, Look)> = Vec::new();
    let mut order: Vec<&Loc> = held.iter().collect();
    order.sort();
    for loc in order {
        let (fixed, look) = entries.get(loc).copied().unwrap_or_default();
        let point = fixed.or_else(|| {
            // As `layout::drawn_at` finds it.
            let name = designated(&nodes_of, function, loc).map(|named| shown(edit, named));
            let here = edit.lines.get(loc).and_then(|line| on_line.get(line)).map(Vec::as_slice).unwrap_or_default();
            crate::layout::pick_place(here, name.as_deref(), |name| by_name.get(name).copied()).map(|place| place.at)
        });
        let Some(point) = point else { continue };
        at.push((loc.clone(), point, look));
    }
    // The selected ones are counted from the top-left corner of the selection.
    let corner =
        |pick: fn(&Point) -> i64| at.iter().filter(|(loc, _, _)| loc.body.len() == frame).map(|(_, point, _)| pick(point)).min().unwrap_or(0);
    let origin = Point { x: corner(|point| point.x), y: corner(|point| point.y) };

    // The function `clipboard`: the selected statements, in the order of the text.
    let statements = outer.iter().filter_map(|loc| scope::statement(function, loc).cloned()).collect();
    let mut clip = edit.derived(File {
        version: 1,
        header_comment: None,
        use_comments: Vec::new(),
        uses: Vec::new(),
        decl: Decl::Function(Function {
            id: function.id,
            comments: Attached::default(),
            name: function.name,
            signature: Signature { generics: Vec::new(), params: Vec::new(), params_end: Vec::new(), outputs: Vec::new(), outputs_end: Vec::new() },
            open: None,
            body: Body { statements, end: Vec::new() },
        }),
        panel: None,
        layout: None,
        terminals: None,
        outline: None,
        icon: None,
        end: Vec::new(),
    });
    let name = clip.intern(CLIPBOARD);
    clip.body_function_mut()?.name = name;

    // What the selection reads from outside, in the order of the text.
    let top: HashSet<Name> = clip.body_function()?.body.statements.iter().flat_map(scope::targets).collect();
    let bound_outside: HashSet<Name> = values
        .iter()
        .filter(|value| match &value.bound {
            Bound::Line(loc, _) | Bound::Head(loc, _) => !held.contains(loc),
            Bound::Input => true,
        })
        .map(|value| value.name)
        .collect();
    let inputs: HashSet<Name> = if frame == 0 { function.signature.params.iter().map(|param| param.name).collect() } else { HashSet::new() };
    let enters = |name: &Name| bound_outside.contains(name) && (!top.contains(name) || inputs.contains(name));
    let (read, waited) = reads_of(clip.body_function()?, false, |statement, loc| value_slots(&clip, judge, statement, loc, |name, _| enters(&name)));
    let waited: HashSet<Name> = waited.into_iter().collect();
    let entering: Vec<Name> = read.into_iter().filter(enters).collect();
    let outside: Vec<Name> = entering.iter().copied().filter(|name| !top.contains(name)).collect();
    let labels: Vec<Name> =
        scope::labels(function).into_iter().filter(|(label, loc)| !held.contains(loc) && waited.contains(label)).map(|(label, _)| label).collect();

    // Its `layout`: a `node … at` entry for each node that has a name, and the routes of the wires between them.
    let clip_function = clip.body_function()?.clone();
    let clip_nodes = entry_index(&clip_function, &index(&clip_function));
    let mut items = Vec::new();
    let drawn = at.iter().any(|(loc, _, _)| loc.body.len() == frame);
    for (loc, point, look) in at {
        let Some(selected) = selected_of(&loc) else { continue };
        let Some(&place_index) = position.get(&selected) else { continue };
        // In the function `clipboard`, the body path of `loc` starts at the selected statement, now at `place_index`.
        let mut body: Vec<Step> = loc.body.get(frame..).map(<[Step]>::to_vec).unwrap_or_default();
        let place = match body.first_mut() {
            Some(first) => {
                first.stmt = place_index;
                Loc { body, index: loc.index }
            }
            None => Loc { body, index: place_index },
        };
        let Some(named) = designated(&clip_nodes, &clip_function, &place) else { continue };
        let point = if loc.body.len() == frame { Point { x: point.x - origin.x, y: point.y - origin.y } } else { point };
        if in_range(point, "nodes").is_err() {
            return Err(EditError::invalid(
                "nodes",
                format!("the nodes selected are more than {MAX_COORDINATE} apart: a copy counts them from their top-left corner"),
            ));
        }
        let in_frame = loc.body.len() == frame;
        items.push((node_item(&mut clip, named, point, look), in_frame));
        if let Some(size) = sizes.get(&loc).copied() {
            items.push((frame_item(&mut clip, named, size), false));
        }
    }
    for (mut item, of_selection) in wires {
        if of_selection {
            shift_wire(&mut clip, &mut item.kind, Point { x: -origin.x, y: -origin.y }, "nodes")?;
        }
        items.push((item, of_selection));
    }
    Ok(Clipped { clip, outer, held, outside, entering, waited: labels, items, origin, drawn })
}

/// The `layout` section of `edit`: the entries of `items`, or none.
pub(crate) fn set_layout(edit: &mut Edit, items: Vec<(LayoutItem, bool)>) {
    let items: Vec<LayoutItem> = items.into_iter().map(|(item, _)| item).collect();
    if !items.is_empty() {
        let id = edit.id();
        edit.file.layout = Some(Layout { id, comments: Attached::default(), items, end: Vec::new() });
    }
}

/// The entries of `items` that are counted from the corner of the selection, moved by `by`.
pub(crate) fn shift_items(edit: &mut Edit, items: &mut [(LayoutItem, bool)], by: Point) -> Result<(), EditError> {
    items.iter_mut().filter(|(_, in_frame)| *in_frame).try_for_each(|(item, _)| shift_entry(edit, item, by, "nodes"))
}

/// An entry moved by `by`: the place of a node, the points of a wire, with the end of an open one.
pub(crate) fn shift_entry(edit: &mut Edit, item: &mut LayoutItem, by: Point, parameter: &'static str) -> Result<(), EditError> {
    match &mut item.kind {
        LayoutKind::Node { at: Some(point), .. } => shifted(edit, point, by, parameter),
        other => shift_wire(edit, other, by, parameter),
    }
}

/// Takes out of the function of `edit` each value and each label that it reads without binding them: left out, or a
/// hole (9.1), as `node.delete` takes out what a node gave. Each on the function as the ones before left it.
pub(crate) fn take_out_all(edit: &mut Edit, judge: &dyn Judge, values: Vec<Name>, labels: Vec<Name>) -> Result<(), EditError> {
    for name in values {
        let found = readers(edit, judge, edit.body_function()?, &Value { name, bound: Bound::Input, seen_in: Vec::new() }, &[]);
        take_out(edit, judge, name, false, &found)?;
    }
    for label in labels {
        let found = label_readers(edit.body_function()?, label);
        take_out(edit, judge, label, true, &found)?;
    }
    Ok(())
}

/// Each name once, in the order first met.
fn once(names: &mut Vec<Name>) {
    let mut seen = HashSet::new();
    names.retain(|name| seen.insert(*name));
}

/// What the fragment reads without binding it where it reads it: its inputs, a name read alone that no line of its body
/// binds (a reader inside a structure that binds it sees that one, R-3), the labels its `after:` waits for and that it
/// lacks.
fn unbound(function: &Function) -> (Vec<Name>, Vec<Name>) {
    let at_top: HashSet<Name> = function.body.statements.iter().flat_map(scope::targets).collect();
    let labels: HashSet<Name> = scope::labels(function).into_iter().map(|(label, _)| label).collect();
    let (read, waited) = reads_of(function, true, slots);
    let mut values: Vec<Name> = function.signature.params.iter().map(|param| param.name).collect();
    values.extend(read.into_iter().filter(|name| !at_top.contains(name)));
    once(&mut values);
    (values, waited.into_iter().filter(|label| !labels.contains(label)).collect())
}

/// Renames, in one pass, each line of the function of `edit` whose name `values` maps, with each reader that sees one
/// of these lines (not the carry, the pattern or the clause of a structure that hides it, R-3), each label that
/// `labels` maps with the `after:` that wait for it, their entries of `layout`, and the outputs of the function, which tell a
/// `wire` entry that ends at one ([`end_of`]).
fn rename_all(edit: &mut Edit, judge: &dyn Judge, values: &HashMap<Name, Name>, labels: &HashMap<Name, Name>) -> Result<(), EditError> {
    let function = edit.body_function()?.clone();
    // The names that the lines of each body bind.
    let mut bound: HashMap<Vec<Step>, HashSet<Name>> = HashMap::new();
    for loc in &scope::all(&function) {
        if let Some(statement) = scope::statement(&function, loc) {
            bound.entry(loc.body.clone()).or_default().extend(scope::targets(statement));
        }
    }
    // Whether a reader in the body `reader` sees a line that binds `name`, and not a head that hides it.
    let sees_line = |name: Name, reader: &[Step]| -> bool {
        for depth in (0..=reader.len()).rev() {
            let Some(path) = reader.get(..depth) else { return false };
            if bound.get(path).is_some_and(|names| names.contains(&name)) {
                return true;
            }
            let Some((last, outer)) = path.split_last() else { return false };
            let held = scope::body(&function, outer).and_then(|body| body.statements.get(last.stmt));
            if held.is_some_and(|statement| scope::head_names(statement, last.sub).contains(&name)) {
                return false;
            }
        }
        false
    };
    let rename_reads = |read: &mut Operand, seen_in: &[Step]| {
        let mut names = Vec::new();
        read_names(read, false, &mut names);
        for name in names {
            if let Some(to) = values.get(&name)
                && sees_line(name, seen_in)
            {
                crate::places::rename_read(read, name, *to);
            }
        }
    };
    let places = value_places(edit, judge, &function, |name, _| values.contains_key(&name));
    let target = edit.body_function_mut()?;
    for (loc, slots_of) in &places {
        let Some(statement) = scope::statement_mut(target, loc) else { continue };
        if let Some(label) = &mut statement.label
            && let Some(to) = labels.get(&label.name)
        {
            label.name = *to;
        }
        if let StatementKind::Binding { targets, .. } = &mut statement.kind {
            for each in targets.iter_mut() {
                if let Target::Name(_, name) = each
                    && let Some(to) = values.get(name)
                {
                    *name = *to;
                }
            }
        }
        for (slot, seen_in) in slots_of {
            if let Some(read) = operand_mut(statement, *slot) {
                rename_reads(read, seen_in);
            }
        }
        for arg in args_mut(statement).into_iter().flat_map(|args| args.iter_mut()) {
            let Arg::After { refs, .. } = arg else { continue };
            for reference in refs.iter_mut() {
                match reference {
                    OrderRef::Value(read) => rename_reads(read, &loc.body),
                    OrderRef::Label(label) => {
                        if let Some(to) = labels.get(&label.name) {
                            label.name = *to;
                        }
                    }
                }
            }
        }
    }
    for output in &mut target.signature.outputs {
        output.name = values.get(&output.name).copied().unwrap_or(output.name);
    }
    let of = |node: &mut NodeRef| {
        let map = if node.is_label { labels } else { values };
        if let Some(to) = map.get(&node.name) {
            node.name = *to;
        }
    };
    for item in edit.file.layout.iter_mut().flat_map(|layout| layout.items.iter_mut()) {
        match &mut item.kind {
            LayoutKind::Frame { node: None, .. } | LayoutKind::Terminal { .. } | LayoutKind::Element { .. } | LayoutKind::Container { .. } => {}
            LayoutKind::Frame { node: Some(node), .. } | LayoutKind::Node { node, .. } => of(node),
            LayoutKind::Wire { from, to, .. } => {
                of(&mut from.node);
                of(&mut to.node);
            }
            LayoutKind::OpenWire { from, .. } => *from = values.get(from).copied().unwrap_or(*from),
        }
    }
    Ok(())
}

/// The named constants of a function (`limit = 240 V`), by name.
fn constants(edit: &Edit, judge: &dyn Judge, function: &Function) -> HashSet<Name> {
    let mut found = HashSet::new();
    for loc in scope::all(function) {
        if let Some(StatementKind::Binding { targets, value: Rhs::Operand(held) }) = scope::statement(function, &loc).map(|line| &line.kind)
            && let [Target::Name(_, name)] = targets.as_ref()
            && (crate::add::is_constant(held) || crate::add::names_a_function(edit, judge, held))
        {
            found.insert(*name);
        }
    }
    found
}

/// Of the constants `among` of the function of `edit`, those whose name nobody chose, each with what it is named after
/// (notation 2.7, "Its name"): an input that it feeds, or `constant`.
fn unchosen(edit: &Edit, judge: &dyn Judge, among: &HashSet<Name>) -> Result<HashMap<Name, String>, EditError> {
    let function = edit.body_function()?;
    let mut found: HashMap<Name, String> = HashMap::new();
    for &name in &constants(edit, judge, function) {
        if among.contains(&name) && labcraft_format::numbering_after(edit.text(name), NAMELESS).is_some() {
            found.insert(name, NAMELESS.to_owned());
        }
    }
    let mut read = Vec::new();
    for loc in scope::all(function) {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        let mut callable = None;
        let mut position = 0;
        for (slot, _) in slots(statement, &loc) {
            // An argument by its position, counted here: `input_name` counts them again for each.
            let at = match slot {
                Slot::Arg(index) if matches!(args(statement).and_then(|args| args.get(index)), Some(Arg::Value { name: None, .. })) => {
                    position += 1;
                    Some(position - 1)
                }
                _ => None,
            };
            read.clear();
            if let Some(operand) = operand(statement, slot) {
                read_names(operand, true, &mut read);
            }
            read.retain(|name| among.contains(name) && !found.contains_key(name));
            if read.is_empty() {
                continue;
            }
            let base = match at {
                Some(at) => callable
                    .get_or_insert_with(|| crate::delete::callee(edit, judge, statement))
                    .as_ref()
                    .and_then(|callable| callable.inputs.get(at).or(callable.inputs.last().filter(|input| input.variadic)))
                    .map(|input| input.name.clone()),
                None => crate::wire::input_name(edit, judge, statement, slot),
            };
            let Some(base) = base else { continue };
            for &name in &read {
                if labcraft_format::numbering_after(edit.text(name), &base).is_some() {
                    found.insert(name, base.clone());
                }
            }
        }
    }
    Ok(found)
}

/// The fragment, in `edit` in place of the file: what it reads from outside taken out, its names free in the function
/// (`taken`, with those of its open wires, `left_open`; `unchosen`, its constants whose name nobody chose there) and, but for its
/// labels, none that R-1 refuses there (`refused`), and the entries of its `layout` that come, moved so that its top-left corner
/// is at `at`; with the `use` lines it needs.
fn prepare(
    edit: &mut Edit,
    judge: &dyn Judge,
    (taken, refused): (&BTreeSet<String>, &BTreeSet<String>),
    (left_open, unchosen_there): (&HashSet<Name>, &HashMap<Name, String>),
    at: Point,
    edited: &mut Edited,
    file: &str,
) -> Result<(Vec<LayoutItem>, Vec<Use>), EditError> {
    let held = constants(edit, judge, edit.body_function()?);
    let unchosen_here = unchosen(edit, judge, &held)?;
    let (values, waited) = unbound(edit.body_function()?);
    take_out_all(edit, judge, values, waited)?;
    crate::open::heads_alone(edit, judge, (taken, refused), left_open, edited, file)?;

    // A name of a line or a label already taken in the function gets a suffix, and its readers in the fragment follow
    // (N-14); a suffix is free in the function and in the fragment, the names its structures bind included. So does a line, which
    // is a value, that bears a name that R-1 refuses in the function.
    let function = edit.body_function()?.clone();
    let mut names: Vec<(Name, bool)> =
        scope::values(&function).into_iter().filter(|value| matches!(value.bound, Bound::Line(..))).map(|value| (value.name, false)).collect();
    names.extend(scope::labels(&function).into_iter().map(|(label, _)| (label, true)));
    let mut seen = HashSet::new();
    names.retain(|named| seen.insert(*named));
    let mut all: BTreeSet<String> = taken.clone();
    all.extend(scope::values(&function).into_iter().map(|value| edit.text(value.name).to_owned()));
    all.extend(names.iter().map(|(name, _)| edit.text(*name).to_owned()));
    let mut all_for_a_value: BTreeSet<String> = all.union(refused).cloned().collect();
    let (mut value_map, mut label_map) = (HashMap::new(), HashMap::new());
    for (name, is_label) in names {
        let from = edit.text(name).to_owned();
        if !taken.contains(&from) && (is_label || !refused.contains(&from)) {
            continue;
        }
        // A constant whose name nobody chose takes the next one of the same base, and its name stays hidden (notation 2.7).
        let base = unchosen_here.get(&name).or_else(|| unchosen_there.get(&name)).filter(|_| !is_label);
        let all_here = if is_label { &all } else { &all_for_a_value };
        let to = base.and_then(|base| fresh_copy(&from, base, all_here)).unwrap_or_else(|| fresh(&from, all_here));
        all.insert(to.clone());
        all_for_a_value.insert(to.clone());
        let to_name = edit.intern(&to);
        if is_label {
            label_map.insert(name, to_name);
            edited.renamed.push(Renamed { file: file.to_owned(), from: format!("#{from}"), to: format!("#{to}") });
        } else {
            value_map.insert(name, to_name);
            edited.renamed.push(Renamed { file: file.to_owned(), from, to });
        }
    }
    rename_all(edit, judge, &value_map, &label_map)?;

    // Of its `layout`, the `node` entries of its nodes and the `wire` entries between them (an order wire from one of
    // its labels too); the rest stays behind.
    let function = edit.body_function()?.clone();
    let nodes_of = index(&function);
    let entries_of = entry_index(&function, &nodes_of);
    let bound: HashSet<Name> = scope::values(&function).into_iter().filter(|value| value.bound != Bound::Input).map(|value| value.name).collect();
    let labels: HashSet<Name> = scope::labels(&function).into_iter().map(|(label, _)| label).collect();
    let mut kept: Vec<(LayoutItem, bool)> = Vec::new();
    let owned = crate::open::owners(edit, &function);
    let entries = edit.file.layout.take().map(|layout| layout.items).unwrap_or_default();
    let outputs = OutputWires::of(edit, judge, &function, &entries);
    for item in entries {
        let (loc, from) = match &item.kind {
            // The terminals of the frame of the clipboard are not those of this one.
            LayoutKind::Frame { node: None, .. } | LayoutKind::Terminal { .. } | LayoutKind::Element { .. } | LayoutKind::Container { .. } => {
                continue;
            }
            LayoutKind::Frame { node: Some(node), .. } | LayoutKind::Node { node, .. } => (named_by(&entries_of, node), None),
            LayoutKind::Wire { from, to, .. } => (end_of(&outputs, &nodes_of, &entries_of, from, to), Some(from.node)),
            LayoutKind::OpenWire { from, .. } => {
                match owned.get(from).map(|value| &value.bound) {
                    Some(Bound::Line(loc, _)) => kept.push((item, loc.body.is_empty())),
                    Some(Bound::Head(..)) => kept.push((item, false)),
                    Some(Bound::Input) | None => {}
                }
                continue;
            }
        };
        let Some(loc) = loc else { continue };
        if from.is_some_and(|from| !(if from.is_label { &labels } else { &bound }).contains(&from.name)) {
            continue;
        }
        kept.push((item, loc.body.is_empty()));
    }
    let corner = |pick: fn(&labcraft_graph::Point) -> &labcraft_graph::Numeral| {
        kept.iter()
            .filter_map(|(item, outer)| match &item.kind {
                LayoutKind::Node { at: Some(point), .. } if *outer => value_of(edit, pick(point)),
                _ => None,
            })
            .min()
    };
    let by = match (corner(|point| &point.x), corner(|point| &point.y)) {
        (Some(x), Some(y)) => Point { x: at.x.saturating_sub(x), y: at.y.saturating_sub(y) },
        _ => Point { x: 0, y: 0 },
    };
    let mut items = Vec::with_capacity(kept.len());
    for (mut item, outer) in kept {
        if outer {
            match &mut item.kind {
                LayoutKind::Node { at: Some(point), .. } => shifted(edit, point, by, "at")?,
                LayoutKind::Node { at: None, .. }
                | LayoutKind::Frame { .. }
                | LayoutKind::Terminal { .. }
                | LayoutKind::Element { .. }
                | LayoutKind::Container { .. } => {}
                wire @ (LayoutKind::Wire { .. } | LayoutKind::OpenWire { .. }) => shift_wire(edit, wire, by, "at")?,
            }
        }
        items.push(item);
    }
    let uses = needed(edit, &edit.file.uses)?;
    Ok((items, uses))
}

/// `fragment.paste`: the body of the function that `text` holds, at the end of the body `frame` of the function of `edit`.
pub(crate) fn paste(edit: &mut Edit, judge: &dyn Judge, text: &str, at: Point, frame: &[Step], edited: &mut Edited) -> Result<(), EditError> {
    if text.len() > MAX_FRAGMENT {
        return Err(too_large("text"));
    }
    in_range(at, "at")?;
    let limits = edit.limits().clone();
    let reading = read(text.as_bytes(), &mut edit.names, &limits);
    let Some(fragment) = reading.file else {
        let why = reading.report.diagnostics().first().map(|diagnostic| diagnostic.message.clone()).unwrap_or_default();
        return Err(EditError::invalid("text", format!("the text does not parse: {why}")));
    };
    let mut changes = Report::for_limits(&limits);
    let fragment = canonicalize(fragment, &reading.source_map, &mut edit.names, &mut changes);
    let Decl::Function(function) = &fragment.decl else {
        return Err(EditError::invalid("text", "the text holds no function with a body, so it has nothing to paste"));
    };
    if function.body.statements.iter().any(loop_only) {
        return Err(EditError::invalid(
            "text",
            "a `next`, a `collect` or an `until` stands only in a loop body, so the body of a function holds none (R-6)",
        ));
    }
    // A library that the paste may import takes its name too (R-1, `a` for `use a.b`), as one already in the file does.
    let mut taken = taken(edit);
    taken.extend(fragment.uses.iter().map(|used| edit.text(used.path.first).to_owned()));
    let mut refused = crate::names::refused(edit, judge);
    refused.extend(edit.file.uses.iter().chain(&fragment.uses).map(|used| edit.text(used.path.first).to_owned()));
    let path = edit.path.clone();
    let left_open: HashSet<Name> = crate::open::names(edit).collect();
    // A constant copied alone feeds nothing in the text: what it is named after is in the function that it came from, when
    // that is this one.
    let copied = constants(edit, judge, function);
    let unchosen = unchosen(edit, judge, &copied)?;
    // The fragment is edited as the file of `edit`, in the names of the file, then the file comes back whatever happens.
    let own = std::mem::replace(&mut edit.file, fragment);
    let own_lines = std::mem::take(&mut edit.lines);
    let prepared = prepare(edit, judge, (&taken, &refused), (&left_open, &unchosen), at, edited, &path);
    let fragment = std::mem::replace(&mut edit.file, own);
    edit.lines = own_lines;
    let (items, uses) = prepared?;

    let Decl::Function(pasted) = fragment.decl else { return Err(EditError::internal("the fragment lost its function")) };
    // A value of the file named after a library that the paste imports takes a suffix (#317) before the fragment comes
    // in: every `a.x` of the file reads that value then, while an `a.x` of the fragment names the library.
    let before = crate::imports::imported(edit);
    let imports: Vec<String> = uses.iter().map(|used| edit.text(used.path.first).to_owned()).filter(|library| !before.contains(library)).collect();
    let brought: BTreeSet<String> = scope::values(&pasted)
        .into_iter()
        .map(|value| value.name)
        .chain(scope::labels(&pasted).into_iter().map(|(label, _)| label))
        .map(|name| edit.text(name).to_owned())
        .collect();
    crate::imports::rename_values(edit, judge, &imports, None, &brought, edited)?;
    for used in uses {
        let same = |other: &Use| other.path.first == used.path.first && other.path.rest == used.path.rest;
        if !edit.file.uses.iter().any(same) {
            edit.file.uses.push(Use { line: None, ..used });
        }
    }
    let body = scope::body_mut(edit.body_function_mut()?, frame).ok_or_else(|| EditError::internal("a frame that went"))?;
    let start = body.statements.len();
    body.statements.extend(pasted.body.statements);
    let end = body.statements.len();
    if !items.is_empty() {
        let id = edit.id();
        // Their ids are those of the fragment, which the entries of the file may bear too.
        let items: Vec<LayoutItem> = items.into_iter().map(|item| LayoutItem { id: edit.id(), ..item }).collect();
        edit.file.layout.get_or_insert_with(|| Layout { id, comments: Attached::default(), items: Vec::new(), end: Vec::new() }).items.extend(items);
    }
    let function = edit.body_function()?;
    let nodes_of = index(function);
    let names: Vec<String> = (start..end)
        .filter_map(|index| designated(&nodes_of, function, &Loc { body: frame.to_vec(), index }).map(|named| shown(edit, named)))
        .collect();
    edited.lists.insert("nodes", names);
    Ok(())
}
