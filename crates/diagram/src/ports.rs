//! The terminals where a wire starts or ends, and the judgement of a wire on them (notation 2.5, 2.6): while a wire is
//! drawn, the canvas lights the terminals that would take it and says why the others refuse it, from the drawing alone,
//! as `wire.connect` would (commands.md 6.7); the command judges it again at the drop (architecture 12.6).

use std::collections::{HashMap, HashSet, VecDeque};

use labcraft_check::primitives::PrimitiveTy;
use labcraft_types::{Fit, FitKey, Ty, TyId, TypeTable, Unit, with_named_units};

use crate::crossing::{self, Crossing};
use crate::graph::{self, Edge, Graph, Kind, StructureKind};
use crate::place::{Placement, TerminalLabel, crossing_in, default_outside};
use crate::reframing::{Names, Source, inputs, waits};
use crate::shape::{Area, Drawing, FieldOf, FieldPill, Holds, PillOf, Port};
use crate::size;
use crate::style;

/// The centres of the terminals of a node in the drawing, in hundredths: its inputs, its outputs, its `after:`.
#[derive(Clone, Debug, Default)]
pub(crate) struct NodeTerminals {
    pub inputs: Vec<(i64, i64)>,
    pub outputs: Vec<(i64, i64)>,
    pub order: Option<(i64, i64)>,
    /// Where it would stand on a call that has none (notation 2.7).
    pub latent_order: Option<(i64, i64)>,
    /// The box of what its `after:` names and `check` does not know (notation 3.4).
    pub waits_on: Option<Area>,
    /// The box of the constant of each input, by input.
    pub constants: Vec<Option<Area>>,
}

/// Where the terminals that the arms of a structure in tabs share are, in hundredths: by the body of the arm, whether it is on
/// its right, and the index of the terminal there.
pub(crate) type Shared = HashMap<(usize, bool, usize), (i64, i64)>;

/// What `shapes` knows of a drawing that the ports need.
pub(crate) struct Context<'a, 'g> {
    pub graph: &'a Graph<'g>,
    pub placement: &'a Placement,
    /// By node of the graph.
    pub terminals: &'a [Option<NodeTerminals>],
    pub shared: &'a Shared,
    /// The structures drawn in tabs, by node of the graph.
    pub tabs: &'a HashSet<usize>,
    pub placed_of: &'a [Option<usize>],
    pub command_names: &'a [Option<String>],
    pub function_outputs: &'a HashSet<&'a str>,
    pub within: &'a dyn Fn(usize) -> Option<usize>,
    pub types: Option<&'a TypeTable>,
    /// Where the pill of each field that an input reads is drawn, by body and wire of the graph (notation 3.3).
    pub field_pills: &'a HashMap<(usize, usize), Area>,
    pub homes: &'a Homes,
    /// The group that draws each wire, by body and wire of the graph, for [`Port::group`].
    pub group_of: &'a HashMap<(usize, usize), usize>,
}

/// The ports of the drawing, the types they carry and which go to which, and the terminal that each constant of
/// `context.homes` goes back onto.
pub(crate) fn build(context: &Context<'_, '_>, drawing: &mut Drawing) {
    let graph = context.graph;
    let terminals = graph.nodes.iter().map(|node| node.inputs.len() + node.outputs.len() + 1).sum::<usize>()
        + graph.bodies.iter().map(|body| body.left.len() + body.right.len()).sum::<usize>();
    let mut ports: Vec<Port> = Vec::with_capacity(terminals);
    let mut types = PortTypes::default();
    // The `after:` that the calls do not have yet, after every other port (notation 2.7).
    let mut latent: Vec<Port> = Vec::new();
    let mut inside: Vec<Port> = Vec::new();
    let style = |family: graph::Family, body: usize| {
        let depth = context.placement.frames.get(body).map_or(0, |frame| frame.depth);
        size::wire_style(family, crate::frame_fill(depth))
    };
    // The outputs of the function, which a bare name names (commands.md 9.2).
    let function_outputs = context.function_outputs;
    let outputs = function_outputs;
    // How many things a bare name can mean as the end of a wire: a `collect` or a `last` by the output of its loop, a node by its line.
    let mut named: HashMap<&str, usize> = HashMap::new();
    let gathers = graph.bodies.iter().flat_map(|of| &of.right).filter(|terminal| matches!(terminal.edge, Edge::Collect | Edge::Last));
    for name in gathers.map(|terminal| terminal.terminal.name.as_str()).chain(graph.nodes.iter().map(|node| node.key.as_str())) {
        *named.entry(name).or_default() += 1;
    }
    // The pills of the fields that each input of a node reads (notation 3.3), in the order of its wires, which is that of the text.
    let mut pills: HashMap<(usize, usize), Vec<FieldPill>> = HashMap::new();
    // The group of the wires at each terminal, by their body and their end there, whatever name reads them: those that start there, and
    // those that end there.
    let mut leaving: HashMap<(usize, graph::End), usize> = HashMap::new();
    let mut entering: HashMap<(usize, graph::End), usize> = HashMap::new();
    for (body, of) in graph.bodies.iter().enumerate() {
        for (index, wire) in of.wires.iter().enumerate() {
            let group = context.group_of.get(&(body, index)).copied();
            if let Some(group) = group {
                leaving.entry((body, wire.from)).or_insert(group);
                entering.entry((body, wire.to)).or_insert(group);
            }
            let field = graph.pills.get(&(body, index)).and_then(|pill| pill.field.as_ref());
            if let (Some(&area), Some(field), graph::End::Node { node, terminal }) = (context.field_pills.get(&(body, index)), field, wire.to) {
                let (path, value, of) = (field.path.clone(), value_of(&wire.name).to_owned(), pill_of(graph, (node, terminal), wire));
                pills.entry((node, terminal)).or_default().push(FieldPill { path, area, value, group, of });
            }
        }
    }
    // The terminals outside of the squares of the loops, by the body, whether it is on its right, and the terminal inside.
    let mut outside: HashMap<(usize, bool, usize), usize> = HashMap::new();
    for (index, node) in graph.nodes.iter().enumerate() {
        let (Some(Some(at)), Some(&Some(placed))) = (context.terminals.get(index), context.placed_of.get(index)) else { continue };
        let structure = matches!(node.kind, Kind::Structure(_));
        // The squares of a loop are found with its frame, below, for its two terminals; those of another structure are its own.
        let (of_a_loop, of_arms) = match &node.kind {
            Kind::Structure(found) if found.kind.loops() => (Some(found), None),
            Kind::Structure(found) => (None, Some(found)),
            _ => (None, None),
        };
        let loop_body = node.bodies.first().copied().filter(|_| of_a_loop.is_some());
        let name = context.command_names.get(index).cloned().flatten().unwrap_or_default();
        let unnamed = node.inputs.iter().filter(|input| input.name.is_empty()).count();
        let mut rank = 0;
        for (input, (terminal, &(x, y))) in node.inputs.iter().zip(&at.inputs).enumerate() {
            // A structure: its selector by the node alone, a carry or an `in` by its name (commands.md 9.2); an outer value
            // read inside is no place to wire.
            let to = if let Kind::Structure(found) = &node.kind {
                // The source of an arm is written in the arm: no wire is drawn to it (commands.md 9.2).
                (!found.is_source(input))
                    .then(|| found.input_name(&name, input, &terminal.name, function_outputs.contains(&name.as_str())))
                    .flatten()
                    .unwrap_or_default()
            } else if name.is_empty() {
                String::new()
            } else if terminal.name.is_empty() {
                rank += 1;
                if unnamed == 1 { name.clone() } else { format!("{name}.{}", rank - 1) }
            } else {
                match terminal.place {
                    Some(place) => format!("{name}.{}.{place}", terminal.name),
                    None => format!("{name}.{}", terminal.name),
                }
            };
            // The end of a range by its place (commands.md 9.2), when it is the hole to fill.
            let the_end = terminal.ends_with_a_hole();
            let to = if the_end && !to.is_empty() { format!("{to}.1") } else { to };
            let value = terminal.reads.first().map(|(_, read)| value_of(read).to_owned()).unwrap_or_default();
            let holds = match terminal.reads.is_empty() {
                true if the_end => Holds::Hole,
                true => held(terminal),
                false => Holds::Wire,
            };
            // Where an outer value crosses the edge of a structure, the body of the notch inside: the frame of the structure can bind the
            // name that the notch shows for another value. The editor looks for the value of the notch from that body (`notch_near`).
            let shown_in = match &node.kind {
                Kind::Structure(found) if input >= found.own_inputs => {
                    found.inputs_at.get(input).and_then(|at| at.first()).and_then(|&(at, notch)| {
                        let inside = graph.bodies.get(*node.bodies.get(at)?)?;
                        inside.left.get(notch)?.shows.map(|(shown_in, _)| shown_in)
                    })
                }
                _ => None,
            };
            // An outer value that crosses the edge of a structure is no wire of that input for a command: it has no group.
            let end = graph::End::Node { node: index, terminal: input };
            let group = entering.get(&(node.body, end)).copied().filter(|_| holds == Holds::Wire);
            let mut never = match &node.kind {
                Kind::Structure(found) if found.is_source(input) => graph::SOURCE.to_owned(),
                _ => String::new(),
            };
            let (mut meets, mut bound) = (false, None);
            // The type of an input of a type variable is that of the input that settles it, as a refusal writes it.
            let mut ty_text = &terminal.ty_text;
            let mut settled_family = terminal.family;
            let (key, family) = match terminal.expects {
                graph::Expects::Type => (Some(Key::Id(terminal.ty)), String::new()),
                graph::Expects::Fixed(ty) => (fixed(ty).map(Key::Fixed), String::new()),
                graph::Expects::Family(family) => (None, family_key(family)),
                graph::Expects::Variable { variable, bound: of_variable } => {
                    // Another input of the same variable that a wire reaches settles it; a literal takes the type
                    // that the call settles (`core.add(x, 1)` with `x` an `f64`).
                    let settled = node.inputs.iter().find(|other| {
                        !std::ptr::eq(*other, terminal)
                            && other.expects == graph::Expects::Variable { variable, bound: of_variable }
                            && !other.reads.is_empty()
                    });
                    match settled {
                        Some(other) => {
                            (meets, bound) = (true, of_variable);
                            (ty_text, settled_family) = (&other.ty_text, other.family);
                            (Some(Key::Id(other.ty)), String::new())
                        }
                        // A variable that only numbers can be: `Number` or `Integer`, not `Bits`, which holds `bool` too.
                        None if of_variable.is_some_and(|bound| !bound.holds(&labcraft_types::Ty::Bool)) => {
                            (None, family_key(graph::Family { base: graph::Base::Number, dimensions: 0 }))
                        }
                        None => (None, String::new()),
                    }
                }
                graph::Expects::Any => (None, String::new()),
                graph::Expects::Never(why) => {
                    never = why.to_owned();
                    (None, String::new())
                }
            };
            let boxed = at.constants.get(input).copied().flatten();
            let port = Port {
                x,
                y,
                placed: Some(placed),
                within: (context.within)(node.body),
                body: shown_in.unwrap_or(node.body),
                input: true,
                order: false,
                frame: false,
                leads: None,
                square: of_arms
                    .and_then(|found| crossing_in(graph, node, found, input))
                    .map(|crossing| crossing.area((x + crossing::terminal_at(), y))),
                facing: None,
                notch: false,
                family,
                never,
                name: to,
                caption: terminal.name.clone(),
                held: ((key.is_none() || meets) && matches!(holds, Holds::Wire | Holds::Constant(_)))
                    .then(|| types.of(context, Key::Id(terminal.ty), &terminal.ty_text))
                    .flatten(),
                ty: key.and_then(|key| types.of(context, key, ty_text)),
                unit: terminal.unit.clone(),
                // A value of a variadic parameter, or an element of an array, whose node names it; not the only element of
                // an array, which keeps one (`[]` has no type of its own).
                removable: !name.is_empty()
                    && (terminal.place.is_some() || (node.per_value == Some(crate::graph::PerValue::Array) && node.inputs.len() > 1)),
                meets,
                bound,
                literal: terminal.seldom().literal.clone().filter(|_| !the_end).unwrap_or_default(),
                constant: boxed.filter(|_| terminal.constant.is_some()),
                unknown: terminal.is_unknown(),
                tag: boxed.filter(|_| terminal.constant.is_none()),
                in_box: terminal.constant.as_deref().and_then(|constant| crate::constant::in_box(constant, terminal.family, false)),
                opening: opening(terminal, settled_family),
                enlarges: terminal.constant.as_ref().is_some_and(|constant| constant.form.enlarges()),
                holds,
                in_parts: terminal.seldom().in_parts.clone(),
                value,
                group,
                style: style(terminal.family, node.body),
                arm: String::new(),
                part: String::new(),
                read: false,
                // The heights that `layout` gives are those of a loop and of the tabs (notation 5.2).
                fixed: (loop_body.is_some() || context.tabs.contains(&index))
                    && graph.notches_at.get(&index).is_some_and(|fixed| fixed.contains_key(&input)),
                required: false,
                latent: false,
                pills: pills.remove(&(index, input)).unwrap_or_default(),
                typed: terminal.seldom().typed,
                untyped_start: terminal.seldom().untyped_start,
                literal_type: terminal.seldom().literal_type.clone(),
                no_notch: terminal.seldom().no_notch.clone(),
                on_panel: String::new(),
                unread: terminal.seldom().unread,
                second_name: terminal.seldom().enters_as.clone().unwrap_or_default(),
            };
            // The arms share the terminal inside of a value that none of them reads: whichever is shown, a wire starts there.
            if port.unread && of_arms.is_some() && context.tabs.contains(&index) {
                inside.push(Port {
                    x: x + 2 * crossing::terminal_at(),
                    body: terminal.seldom().bound_in.unwrap_or(port.body),
                    input: false,
                    frame: true,
                    notch: true,
                    name: port.enters_as().to_owned(),
                    fixed: false,
                    ..port.clone()
                });
            }
            // A constant never goes back onto the header of a structure.
            if !structure
                && let Some(&(goes_back, size)) = context.homes.get(&(index, input))
                && let Some(constant) = drawing.placed.get_mut(goes_back)
            {
                constant.home = home(&port, size);
            }
            if let (Some(body), Some(&(_, left))) = (loop_body, of_a_loop.and_then(|found| found.inputs_at.get(input)?.first())) {
                outside.entry((body, false, left)).or_insert(ports.len());
            }
            ports.push(port);
        }
        for (rank, (terminal, &(x, y))) in node.outputs.iter().zip(&at.outputs).enumerate() {
            let value = node.values.get(rank).cloned().flatten();
            let bound = value.filter(|value| is_plain(value));
            // An output that binds `_` or the `next x` of a loop is named by its node, and a wire from it gives it a name (commands.md 9.2):
            // not that of a structure, which has no signature to name it by.
            let from = match &bound {
                Some(value) => value.clone(),
                None if !structure && !name.is_empty() && !terminal.name.is_empty() => format!("{name}.{}", terminal.name),
                None => String::new(),
            };
            // Of a hole with a name, which a wire fills: not that of a line that gives an output of the function, which is an end by itself.
            let is_hole = matches!(&node.kind, Kind::Constant { value, .. } if value.is_hole())
                && bound.as_ref().is_some_and(|name| node.body != 0 || !context.function_outputs.contains(name.as_str()));
            let end = graph::End::Node { node: index, terminal: rank };
            let group = leaving.get(&(node.body, end)).copied().filter(|_| !from.is_empty());
            let port = Port {
                x,
                y,
                placed: Some(placed),
                within: (context.within)(node.body),
                body: node.body,
                input: false,
                order: false,
                frame: false,
                leads: None,
                facing: None,
                square: of_arms.map(|_| Crossing::passing(terminal).area((x - crossing::terminal_at(), y))),
                notch: false,
                family: family_key(terminal.family),
                never: String::new(),
                name: from,
                caption: terminal.name.clone(),
                ty: types.of(context, Key::Id(terminal.ty), &terminal.ty_text),
                held: None,
                unit: terminal.unit.clone(),
                removable: false,
                meets: false,
                bound: None,
                literal: String::new(),
                constant: None,
                unknown: false,
                tag: None,
                in_box: None,
                opening: crate::Opening::Field,
                enlarges: false,
                holds: if is_hole { Holds::Hole } else { Holds::Nothing },
                value: bound.unwrap_or_default(),
                in_parts: Vec::new(),
                group,
                style: style(terminal.family, node.body),
                arm: String::new(),
                part: String::new(),
                read: false,
                fixed: (loop_body.is_some() || context.tabs.contains(&index))
                    && graph.outputs_at.get(&index).is_some_and(|fixed| fixed.contains_key(&rank)),
                required: false,
                latent: false,
                pills: Vec::new(),
                typed: false,
                untyped_start: false,
                literal_type: None,
                no_notch: None,
                on_panel: String::new(),
                unread: false,
                second_name: String::new(),
            };
            if let Some(body) = loop_body {
                outside.insert((body, true, rank), ports.len());
            }
            ports.push(port);
        }
        // A call that has none has one where it would stand, when a command can name it (notation 2.7).
        let order = match (at.order, at.latent_order) {
            (Some(at), _) => Some((at, false)),
            // `after:` is an argument of a call (spec 5.3): a construction or a variant has none.
            (None, Some(at)) if !name.is_empty() && matches!(node.kind, Kind::Call { .. } | Kind::Ui { .. }) => Some((at, true)),
            _ => None,
        };
        if let Some(((x, y), is_latent)) = order
            && !structure
        {
            let port = Port {
                x,
                y,
                placed: Some(placed),
                within: (context.within)(node.body),
                body: node.body,
                input: true,
                order: true,
                frame: false,
                leads: None,
                square: None,
                facing: None,
                notch: false,
                family: String::new(),
                never: String::new(),
                name: if name.is_empty() { String::new() } else { format!("{name}.after") },
                caption: "after".to_owned(),
                ty: None,
                held: None,
                unit: None,
                removable: false,
                meets: false,
                bound: None,
                literal: String::new(),
                constant: at.waits_on,
                unknown: false,
                tag: None,
                in_box: None,
                opening: crate::Opening::Field,
                enlarges: false,
                holds: node.unknown_after.clone().filter(|_| !is_latent).map_or(Holds::Nothing, Holds::Constant),
                value: String::new(),
                in_parts: Vec::new(),
                group: None,
                style: style(graph::Family::ORDER, node.body),
                arm: String::new(),
                part: String::new(),
                read: false,
                fixed: false,
                required: false,
                latent: is_latent,
                pills: Vec::new(),
                typed: false,
                untyped_start: false,
                literal_type: None,
                no_notch: None,
                on_panel: String::new(),
                unread: false,
                second_name: String::new(),
            };
            if is_latent {
                latent.push(port);
            } else {
                ports.push(port);
            }
        }
    }
    for (body, of) in graph.bodies.iter().enumerate() {
        let Some(frame) = context.placement.frames.get(body) else { continue };
        let placed = of.owner.and_then(|owner| context.placed_of.get(owner).copied().flatten());
        // The structure that holds the body, as a command names it.
        let owner_name = of.owner.and_then(|owner| context.command_names.get(owner).cloned().flatten()).unwrap_or_default();
        // The first wire at each terminal of the frame, found once for all: a function can have tens of thousands of them.
        let mut at_edge: HashMap<graph::End, &graph::Wire> = HashMap::new();
        for wire in &of.wires {
            if let graph::End::Left(_) = wire.from {
                at_edge.entry(wire.from).or_insert(wire);
            }
            if let graph::End::Right(_) = wire.to {
                at_edge.entry(wire.to).or_insert(wire);
            }
        }
        for (right, terminals, heights) in [(false, &of.left, &frame.left), (true, &of.right, &frame.right)] {
            let edge = if right { frame.x + frame.width } else { frame.x };
            for (index, (terminal, &height)) in terminals.iter().zip(heights).enumerate() {
                let crossing = Crossing::of(terminal);
                let shared = context.shared.get(&(body, right, index)).copied();
                let (x, y) = shared.unwrap_or_else(|| terminal.stands((edge, frame.y + height), right));
                let (input, name) = match (terminal.edge, right) {
                    (Edge::Output, true) if body == 0 => (true, format!("output {}", terminal.terminal.name)),
                    // What a body is given: an input of the function, a carry, an `in` clause, a value bound by a pattern,
                    // an outer value read inside.
                    // One that nothing reads yet goes by the name by which it enters.
                    (Edge::Input | Edge::Register | Edge::In | Edge::Range | Edge::Bound | Edge::Notch, false) => {
                        (false, terminal.terminal.seldom().enters_as.as_ref().unwrap_or(&terminal.terminal.name).clone())
                    }
                    // What a body gives its structure: `next x` of a carry, a `collect`, a `last` and a `yield` by the output they
                    // give, the `until` by the loop alone (commands.md 9.2). A `collect` or a `last` by its line when that output has
                    // the name of another loop's, of another node or of an output of the function.
                    (Edge::Register, true) if !owner_name.is_empty() => {
                        let carry = terminal.terminal.name.strip_prefix("next ").unwrap_or(&terminal.terminal.name);
                        (true, format!("{owner_name}.next.{carry}"))
                    }
                    (Edge::Until, true) if !owner_name.is_empty() => (true, format!("{owner_name}.until")),
                    // A `next x` that a structure binds is no value to name it by: the `yield` keeps its `arm`, the `collect` has no
                    // name.
                    (Edge::Yield, true) if is_plain(&terminal.terminal.name) && !terminal.terminal.name.contains(' ') => {
                        (true, terminal.terminal.name.clone())
                    }
                    (Edge::Collect | Edge::Last, true) if is_plain(&terminal.terminal.name) && !terminal.terminal.name.contains(' ') => {
                        // Its own loop, when its line bears that name, leaves it to the `collect`.
                        let output = terminal.terminal.name.as_str();
                        let own = of.owner.and_then(|owner| graph.nodes.get(owner)).is_some_and(|owner| owner.key == output);
                        let of_the_function = outputs.contains(&output);
                        let alone = !of_the_function && named.get(output).copied().unwrap_or_default() <= 1 + usize::from(own);
                        let name = match (alone, terminal.line) {
                            (false, 0) if of_the_function => String::new(),
                            (true, _) | (_, 0) => output.to_owned(),
                            (false, line) => format!("@{line}"),
                        };
                        (true, name)
                    }
                    _ => (right, String::new()),
                };
                let arm = if right && terminal.edge == Edge::Yield && !name.is_empty() { of.traced.clone() } else { String::new() };
                // The part it stands for, as `structure.remove_part` names it: a carry has one on each edge.
                let caption = &terminal.terminal.name;
                let carry = caption.strip_prefix("next ").unwrap_or(caption);
                let part = match (terminal.edge, right) {
                    (Edge::Register, _) if is_plain(carry) => format!("carry {carry}"),
                    (Edge::In | Edge::Range, false) if is_plain(caption) => format!("in {caption}"),
                    (Edge::Collect, true) if is_plain(caption) && !caption.contains(' ') => format!("collect {caption}"),
                    (Edge::Last, true) if is_plain(caption) && !caption.contains(' ') => format!("last {caption}"),
                    // The `until` of a `for`, which it can lose (commands.md 9.10); a `loop` keeps its own.
                    (Edge::Until, true)
                        if of
                            .owner
                            .and_then(|owner| graph.nodes.get(owner))
                            .is_some_and(|owner| matches!(&owner.kind, Kind::Structure(structure) if structure.kind == StructureKind::For)) =>
                    {
                        "until".to_owned()
                    }
                    _ => String::new(),
                };
                let (end, groups) = if right { (graph::End::Right(index), &entering) } else { (graph::End::Left(index), &leaving) };
                let wire = at_edge.get(&end).copied();
                let value = match (input, wire) {
                    (true, Some(wire)) => value_of(&wire.name).to_owned(),
                    (false, _) => terminal.terminal.name.clone(),
                    (true, None) => String::new(),
                };
                // The constant of a `next`, which the drawing shows as a node in the body (notation 5.1), is what it holds.
                let written =
                    wire.filter(|_| terminal.edge == Edge::Register).and_then(|wire| next_constant(graph, wire.from)).and_then(|(node, constant)| {
                        let placed = context.placed_of.get(node).copied().flatten().and_then(|placed| drawing.placed.get(placed))?;
                        Some((placed, constant))
                    });
                let holds = match (input, wire, &written) {
                    (true, _, Some((_, constant))) if constant.is_hole() => Holds::Hole,
                    (true, _, Some((_, constant))) => Holds::Constant(constant.text.clone()),
                    (true, Some(_), None) => Holds::Wire,
                    (true, None, None) => held(&terminal.terminal),
                    (false, ..) => Holds::Nothing,
                };
                let label = TerminalLabel::of(terminal);
                let inside = label.constant.as_ref();
                let constant = inside
                    .map(|boxed| (label.at(right, edge).constant, boxed.top(frame.y + height), boxed.width, boxed.height))
                    .or_else(|| default_outside(terminal).map(|(default, out)| default.area(edge - out, frame.y + height)));
                let port = Port {
                    x,
                    y,
                    placed,
                    within: (context.within)(body),
                    // An outer value read inside is the value of a body around, the one that binds the name that its notch shows.
                    body: terminal.terminal.seldom().bound_in.or(terminal.shows.map(|(shown_in, _)| shown_in)).unwrap_or(body),
                    input,
                    order: false,
                    frame: true,
                    leads: groups.get(&(body, end)).copied().filter(|_| terminal.edge == Edge::Notch),
                    facing: crossing.as_ref().and_then(|_| outside.get(&(body, right, index)).copied()),
                    // Of a loop or of the function, on the edge of its frame; an arm in tabs shares that of its structure.
                    square: match (&crossing, shared) {
                        (Some(crossing), _) => Some(crossing.area((edge, frame.y + height))),
                        (None, Some((x, y))) => {
                            let edge = if right { x + crossing::terminal_at() } else { x - crossing::terminal_at() };
                            Some(Crossing::passing(&terminal.terminal).area((edge, y)))
                        }
                        (None, None) => None,
                    },
                    notch: terminal.edge == Edge::Notch,
                    family: family_key(terminal.terminal.family),
                    // An element parameter is no value: its `ui.get` and `ui.set` nodes name it (spec 10.1).
                    never: if terminal.edge == Edge::Element {
                        "an element parameter is no value: a `ui.get` reads it and a `ui.set` writes it, naming it (10.1)".to_owned()
                    } else {
                        String::new()
                    },
                    name,
                    caption: terminal.terminal.name.clone(),
                    // An `until` takes a `bool`, also where a hole says no type.
                    ty: match terminal.edge {
                        Edge::Until => types.of(context, Key::Fixed(Ty::Bool), "bool"),
                        _ => types.of(context, Key::Id(terminal.terminal.ty), &terminal.terminal.ty_text),
                    },
                    held: None,
                    unit: terminal.terminal.unit.clone(),
                    removable: false,
                    meets: false,
                    bound: None,
                    literal: match &written {
                        Some((node, _)) => node.literal.clone(),
                        None => terminal.terminal.seldom().literal.clone().unwrap_or_default(),
                    },
                    constant: written.as_ref().map_or(constant, |(node, _)| node.constant),
                    unknown: written.as_ref().map_or(terminal.terminal.is_unknown(), |(_, constant)| constant.is_unknown()),
                    tag: None,
                    in_box: match &written {
                        Some((node, _)) => node.in_box,
                        None => terminal
                            .terminal
                            .constant
                            .as_deref()
                            .and_then(|constant| crate::constant::in_box(constant, terminal.terminal.family, false)),
                    },
                    opening: match &written {
                        Some((node, constant)) if !constant.is_hole() => node.opening,
                        _ => opening(&terminal.terminal, terminal.terminal.family),
                    },
                    enlarges: false,
                    holds,
                    in_parts: terminal.terminal.seldom().in_parts.clone(),
                    value,
                    // A notch has the wire of the value that it shows, where that value starts; not a field (`s.low`), whose wire is of all `s`.
                    group: match terminal.shows {
                        Some(shown) => leaving.get(&shown).copied().filter(|_| !caption.contains('.')),
                        None => groups.get(&(body, end)).copied(),
                    },
                    style: style(terminal.terminal.family, body),
                    arm,
                    part,
                    read: !input && wire.is_some(),
                    fixed: body == 0
                        && if right { graph.terminals_at.right.contains_key(&index) } else { graph.terminals_at.left.contains_key(&index) },
                    required: terminal.is_required(),
                    latent: false,
                    pills: Vec::new(),
                    typed: false,
                    untyped_start: false,
                    literal_type: None,
                    no_notch: None,
                    on_panel: String::new(),
                    unread: terminal.terminal.seldom().unread,
                    second_name: terminal.terminal.seldom().enters_as.clone().unwrap_or_default(),
                };
                let inside = ports.len();
                if let Some(other) = port.facing.and_then(|other| ports.get_mut(other)) {
                    (other.facing, other.square) = (Some(inside), port.square);
                }
                ports.push(port);
            }
        }
    }
    ports.append(&mut inside);
    // A name that two values of one body bear names neither (`edit.ambiguous`): an output of a node is then named after its
    // node, and a terminal of the frame of a structure not at all. Reading a name that is an input of the function and an
    // output reads the input (R-2): the input keeps it, and a node that binds the output is named after its node. A notch is no value
    // of the frame: what it shows, also what the line of a second name reads (`n` for `r = n`), takes no name from one that is.
    let gives = |port: &Port| !port.input && !port.notch && !port.name.is_empty();
    let mut counts: HashMap<(usize, &str), usize> = HashMap::new();
    for port in ports.iter().filter(|port| gives(port)) {
        *counts.entry((port.body, port.name.as_str())).or_insert(0) += 1;
    }
    let inputs: HashSet<&str> =
        ports.iter().filter(|port| port.frame && !port.input && port.placed.is_none()).map(|port| port.name.as_str()).collect();
    let mut renamed: Vec<(usize, String)> = Vec::new();
    for (index, port) in ports.iter().enumerate().filter(|(_, port)| gives(port)) {
        if port.frame && port.placed.is_none() {
            continue;
        }
        let of_an_input = port.body == 0 && inputs.contains(port.name.as_str());
        if of_an_input || counts.get(&(port.body, port.name.as_str())).is_some_and(|&count| count > 1) {
            let node = port.placed.and_then(|placed| drawing.placed.get(placed)).filter(|node| node.body == port.body);
            let name = match node {
                Some(node) if !node.name.is_empty() && !port.caption.is_empty() && port.caption != "_" => format!("{}.{}", node.name, port.caption),
                _ => String::new(),
            };
            renamed.push((index, name));
        }
    }
    drop((counts, inputs));
    for (index, name) in renamed {
        if let Some(port) = ports.get_mut(index) {
            port.name = name;
        }
    }
    // A terminal whose value nothing reads has its open wire (spec 11), found by the name of that value.
    let mut groups: HashMap<(usize, &str), usize> = HashMap::new();
    for (index, group) in drawing.groups.iter().enumerate() {
        if let Some(wire) = &group.wire {
            groups.entry((wire.body, wire.value.as_str())).or_insert(index);
        }
    }
    // By node, for `Drawing::latent_order_of`.
    latent.sort_by_key(|port| port.placed);
    ports.append(&mut latent);
    ports.shrink_to_fit();
    let is_open = |group: usize| drawing.groups.get(group).and_then(|group| group.wire.as_ref()).is_some_and(|wire| wire.open.is_some());
    for port in ports.iter_mut().filter(|port| !port.input && !port.value.is_empty() && port.group.is_none()) {
        port.group = groups.get(&(port.body, port.value.as_str())).copied().filter(|&group| is_open(group));
    }
    types.fields.resize_with(types.keys.len(), Vec::new);
    drawing.fields = types.fields;
    drawing.type_keys = types.keys;
    drawing.types = types.texts;
    drawing.ports = ports;
}

/// The types of the ports, each once, for [`Drawing::types`], [`Drawing::type_keys`] and [`Drawing::fields`].
#[derive(Default)]
struct PortTypes {
    keys: Vec<FitKey>,
    texts: Vec<String>,
    /// The fields of each struct, listed when it is first met, their types in the table too.
    fields: Vec<Vec<FieldOf>>,
    class_of: HashMap<(FitKey, String), usize>,
}

impl PortTypes {
    /// The index of a type, whose text is `text`; none for what `check` does not know, which takes anything.
    fn of(&mut self, context: &Context<'_, '_>, key: Key, text: &str) -> Option<usize> {
        let types = context.types?;
        let (key, id) = match key {
            Key::Id(ty) if types.has_error(ty) => return None,
            Key::Id(ty) => (types.fit_key(ty), Some(ty)),
            Key::Fixed(ty) => (FitKey::of(&ty)?, None),
        };
        let class = self.intern(key, text.to_owned());
        if let Some(of) = id.and_then(|id| context.graph.fields.get(&id))
            && self.fields.get(class).is_none_or(Vec::is_empty)
        {
            let listed: Vec<FieldOf> = of
                .iter()
                .map(|field| FieldOf {
                    path: field.path.clone(),
                    ty: (!types.has_error(field.ty)).then(|| self.intern(types.fit_key(field.ty), field.text.clone())),
                    family: family_key(field.family),
                })
                .collect();
            if self.fields.len() <= class {
                self.fields.resize_with(class + 1, Vec::new);
            }
            if let Some(slot) = self.fields.get_mut(class) {
                *slot = listed;
            }
        }
        Some(class)
    }

    fn intern(&mut self, key: FitKey, text: String) -> usize {
        *self.class_of.entry((key, text.clone())).or_insert_with(|| {
            self.keys.push(key);
            self.texts.push(text);
            self.keys.len() - 1
        })
    }
}

/// A type that a port carries or takes: one of the table, or a parameter of a primitive.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Key {
    Id(TyId),
    Fixed(Ty),
}

/// The type of a parameter of a primitive of a fixed type (appendix A): a number without a unit for `f64`.
fn fixed(ty: PrimitiveTy) -> Option<Ty> {
    if let Some(kind) = ty.number_kind() {
        return Some(Ty::Number { kind, unit: Unit::ONE });
    }
    Some(match ty {
        PrimitiveTy::Bool => Ty::Bool,
        PrimitiveTy::Text => Ty::String,
        PrimitiveTy::Bytes => Ty::Bytes,
        PrimitiveTy::Timestamp => Ty::Timestamp,
        PrimitiveTy::Duration => Ty::Duration,
        PrimitiveTy::Error => Ty::ErrorValue,
        _ => return None,
    })
}

/// What a terminal that no wire reaches holds (notation 2.5).
fn held(terminal: &graph::Terminal) -> Holds {
    match (&terminal.constant, &terminal.seldom().default) {
        (Some(_), _) if terminal.is_left_out() => Holds::Missing,
        (Some(_), _) if terminal.is_hole() => Holds::Hole,
        (Some(constant), _) => Holds::Constant(constant.text.clone()),
        (None, Some(default)) => Holds::Default(default.clone()),
        (None, None) => Holds::Missing,
    }
}

/// The node of a constant that a line `next x = 2.0` writes, and that constant, when the wire of the `next` leaves from it.
fn next_constant<'g>(graph: &'g Graph<'_>, from: graph::End) -> Option<(usize, &'g crate::constant::Constant)> {
    let graph::End::Node { node, .. } = from else { return None };
    let found = graph.nodes.get(node)?;
    let Kind::Constant { value, .. } = &found.kind else { return None };
    let next = found.values.first().and_then(Option::as_deref).is_some_and(|value| value.starts_with("next."));
    next.then_some((node, value))
}

/// What edits the constant of a terminal (notation 2.7): by the shape of the one it holds; without one (a wire, a default, a
/// hole, nothing), by its type, of `family`, the list of its values when they are picked and never typed, a boolean among
/// them, which has nothing to change yet.
fn opening(terminal: &graph::Terminal, family: graph::Family) -> crate::Opening {
    match (&terminal.constant, family) {
        (Some(constant), _) if !constant.is_hole() && !constant.is_unknown() => constant.form.opening(),
        (_, graph::Family { base: graph::Base::Enum | graph::Base::Error | graph::Base::Function | graph::Base::Bool, dimensions: 0 }) => {
            crate::Opening::List
        }
        _ => crate::Opening::Field,
    }
}

/// A family as the judgement compares it; empty for one that a type variable or an error leaves unknown.
fn family_key(family: graph::Family) -> String {
    match family.base {
        graph::Base::Unknown if family.dimensions == 0 => String::new(),
        base => format!("{base:?}/{}", family.dimensions),
    }
}

/// How many dimensions the values of a family have, by its key ([`Port::family`]): 0 for a value that is no array.
pub(crate) fn dimensions_of(key: &str) -> u8 {
    key.rsplit_once('/').and_then(|(_, dimensions)| dimensions.parse().ok()).unwrap_or(0)
}

/// Whether a value of the family `found` goes to an input that takes the family `expected`: the same family, or for an
/// array of a type variable (`Unknown/1`), an array of as many dimensions.
fn family_fits(found: &str, expected: &str) -> bool {
    match expected.strip_prefix("Unknown/") {
        Some(dimensions) => found.rsplit_once('/').is_some_and(|(_, found)| found == dimensions),
        None => found == expected,
    }
}

/// A family as a message says what an input takes: `a number`, `bool`.
fn family_text(key: &str) -> String {
    let (base, dimensions) = key.split_once('/').unwrap_or((key, "0"));
    if dimensions != "0" {
        return "an array".to_owned();
    }
    match base {
        "Number" => "a number",
        "Bool" => "bool",
        "Text" => "string",
        "Error" => "error",
        "Session" => "a session",
        "Queue" => "a queue",
        "Notifier" => "a notifier",
        "Function" => "a function",
        _ => "a value of another family",
    }
    .to_owned()
}

/// The named constants that could go back onto their terminal. The key is the input that alone reads the constant: its node
/// in the graph, and its place there. The value is the index of the constant in `placed`, and the size of its box on that
/// input, in hundredths.
pub(crate) type Homes = HashMap<(usize, usize), (usize, (i64, i64))>;

/// Where a named constant goes back (notation 2.7, "Moving"): onto `reader`, the input of a node that alone reads it, in a
/// box of the size `(width, height)` that ends a step of the grid before that terminal, as the pills of a node stand
/// (notation 3.2). None for an input that no constant can be written on: one that no command names, or that takes no value,
/// as the template of a `string.format`.
fn home(reader: &Port, (width, height): (i64, i64)) -> Option<crate::shape::Home> {
    if !reader.never.is_empty() || reader.name.is_empty() {
        return None;
    }
    let end = reader.x - crate::style::terminal() / 2 - crate::style::grid();
    Some(crate::shape::Home { to: reader.name.clone(), area: (end - width, reader.y - height / 2, width, height), within: reader.within })
}

/// What of the input `terminal` of the node `node` the wire `wire` gives, for the pill before it. An input holds a constant and a wire when it
/// is a range from a constant to that wire, or an array written there that reads it.
fn pill_of(graph: &Graph<'_>, (node, terminal): (usize, usize), wire: &graph::Wire) -> PillOf {
    let Some(node) = graph.nodes.get(node) else { return PillOf::Input };
    let holds_a_constant = node.inputs.get(terminal).is_some_and(|input| input.constant.is_some());
    let is_the_end = || matches!(&node.kind, Kind::Structure(found) if wire.read.is_some_and(|read| found.is_range_end(terminal, read)));
    match (graph.range_of(node, terminal), holds_a_constant) {
        (Some(_), constant) if constant || is_the_end() => PillOf::End,
        (None, true) => PillOf::Element,
        _ => PillOf::Input,
    }
}

/// The value that a wire bears, without the field it reads: `step` for `step.low`.
pub fn value_of(name: &str) -> &str {
    name.split('.').next().unwrap_or_default()
}

/// A name that a body binds, which `from` takes as it is: not `_`, not `next.x`.
pub(crate) fn is_plain(value: &str) -> bool {
    !value.is_empty() && value != "_" && !value.contains('.') && !value.starts_with('@')
}

/// Why a wire is refused, as `wire.connect` would say it (commands.md 3, 6.7).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// `wire.type_mismatch`, `wire.cycle`, `wire.out_of_scope`, `wire.occupied`, or `params.invalid` for what a later
    /// step of M1 edits.
    pub code: &'static str,
    pub message: String,
}

/// What a terminal would do with a wire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// It takes it; `replaces` when it holds a wire or a constant that the wire replaces (notation 2.4). `exits`: the
    /// bodies of the loops that the wire leaves, from the inside out, each of which takes the value out (commands.md 6.7,
    /// `through`); the type is then judged by `wire.connect`, after the passages.
    Takes { replaces: bool, exits: Vec<usize> },
    /// It refuses it. A wire of the wrong type alone is `wrong_type`: the setting "accept it" writes it anyway.
    Refused { refusal: Refusal, wrong_type: bool },
}

/// What each port would do with a wire drawn from `from`, by its index in [`Drawing::ports`]: none for a port that is
/// no end of such a wire (the same direction, or one that no command wires yet). From an input, the wire goes back to an
/// output: each output is judged as the start of a wire to `from`. The notch of a field (`s.low`) starts a wire of that path, which only a port
/// that [`takes_field`] takes.
pub fn wiring(drawing: &Drawing, from: usize) -> Vec<Option<Verdict>> {
    wiring_as(drawing, from, None)
}

/// [`wiring`] of a wire that reads the field `field` of the value of the output `from` (notation 2.7, "A field of a
/// struct"): each input judged as for a wire of the type of the field, as `wire.connect` judges a path (commands.md 9.11).
/// Only an input that [`takes_field`] is an end of it, or a hole with a name.
pub fn field_wiring(drawing: &Drawing, from: usize, field: &FieldOf) -> Vec<Option<Verdict>> {
    let verdicts = wiring_as(drawing, from, Some(field));
    verdicts.into_iter().zip(&drawing.ports).map(|(verdict, port)| verdict.filter(|_| takes_field(port) || crate::holes::is_hole(port))).collect()
}

/// Whether a field can go to `target` (commands.md 9.11): an input of a node, a carry or a value of an array included.
/// An order, an output of the function and a part of a structure take the value itself.
pub fn takes_field(target: &Port) -> bool {
    target.input && !target.order && !target.frame && target.placed.is_some()
}

/// A field of the value of `source`, offered to the input `target` (notation 2.7, "A field of a struct"): its path after
/// the value, its type as the language writes it, and why it does not fit, when it does not.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldFit {
    pub path: String,
    pub ty: String,
    pub refusal: Option<Refusal>,
}

impl FieldFit {
    pub fn fits(&self) -> bool {
        self.refusal.is_none()
    }

    /// Why it does not fit; empty when it does.
    pub fn why(&self) -> &str {
        self.refusal.as_ref().map_or("", |refusal| refusal.message.as_str())
    }
}

/// The fields of the struct that a wire from the output `source` carries, as `check` lists them, each judged as a wire of
/// its type to `target`, as `wire.connect` judges a path (commands.md 9.11). Empty when it carries no struct, or when no
/// field goes to `target` ([`takes_field`]).
pub fn fields_for(drawing: &Drawing, source: &Port, target: &Port) -> Vec<FieldFit> {
    if source.input || !takes_field(target) {
        return Vec::new();
    }
    let Some(fields) = source.ty.and_then(|ty| drawing.fields.get(ty)) else { return Vec::new() };
    fields
        .iter()
        .map(|field| FieldFit {
            path: field.path.clone(),
            ty: field.ty.and_then(|ty| drawing.types.get(ty)).cloned().unwrap_or_default(),
            refusal: refusal_of(drawing, (field.ty, &field.family), target, 0),
        })
        .collect()
}

fn wiring_as(drawing: &Drawing, from: usize, field: Option<&FieldOf>) -> Vec<Option<Verdict>> {
    let mut verdicts = judged(drawing, from, field, &drawing.ports);
    crate::holes::judge_holes(drawing, from, field, &mut verdicts);
    verdicts
}

/// What each of `ends`, ports of the drawing or that it would have, would do with a wire drawn from the port `from`, as [`wiring`] says.
pub(crate) fn judged(drawing: &Drawing, from: usize, field: Option<&FieldOf>, ends: &[Port]) -> Vec<Option<Verdict>> {
    let Some(start) = drawing.ports.get(from) else { return vec![None; ends.len()] };
    let reading = field.filter(|_| !start.input);
    let graph = Dependencies::of(drawing);
    let values = Values::of(drawing);
    let mut makers = HashMap::new();
    let mut made_by = |source| values.made_by(source, &mut makers);
    let ahead = if start.input { None } else { made_by(start).map(|placed| graph.reaching(placed)) };
    // Only a wire to an output of the function asks what reads that output back; what reads each one, once each.
    let readers = (!start.input || start.placed.is_none()).then(|| Readers::of(drawing));
    let mut read_back: HashMap<&str, ReadBack<'_>> = HashMap::new();
    let behind = match start.placed {
        _ if !start.input => None,
        Some(placed) => Some(graph.reached(drawing, placed)),
        None => readers.as_ref().map(|readers| walk(&graph.readers, readers.back(start).nodes)),
    };
    // What each structure reads, deep, once each.
    let mut upstream: HashMap<usize, HashSet<usize>> = HashMap::new();
    ends.iter()
        .map(|port| {
            // The source of an arm has no name, and says why it takes no wire.
            let nowhere = port.name.is_empty() && port.never.is_empty();
            if port.input == start.input || start.name.is_empty() || nowhere {
                return None;
            }
            let (source, target) = if start.input { (port, start) } else { (start, port) };
            let cycle = match (made_by(source), target.placed) {
                (Some(made_by), Some(reader)) => {
                    let holder = lifted(drawing, reader, drawing.placed.get(made_by).map_or(source.body, |node| node.body));
                    match (&ahead, &behind, holder) {
                        (_, _, Some(holder)) if holder == made_by => true,
                        (Some(reaching), _, Some(holder)) => reaching.contains(&holder),
                        (_, Some(reached), Some(_)) => reached.contains(&made_by),
                        // A part inside a structure (`next`, `until`, `collect`, `yield`) is read by its structure: no reader
                        // outside for a value inside it, but a value from outside, out of a structure beside it, closes a
                        // cycle when that structure reads, deep, what the structure of the part makes (commands.md 6.7).
                        _ if target.frame => target.placed.is_some_and(|structure| {
                            lifted(drawing, made_by, target.body).is_none() && lifted_cycle(drawing, &graph, &mut upstream, made_by, structure)
                        }),
                        // A value taken out of an arm (commands.md 6.7): the structures around it give it, in the body
                        // that both see, so the reader there must not feed the outermost of them.
                        _ => lifted_cycle(drawing, &graph, &mut upstream, made_by, reader),
                    }
                }
                // A carry or a clause taken out of its loop (commands.md 6.7, `through`), or the name of a line that reads a value
                // from outside its structure (`n = s`): the structure gives it, so a reader outside that feeds the structure
                // closes a cycle.
                (None, Some(reader)) if source.frame && !source.input => match drawing.bodies.get(source.body).and_then(|body| body.owner) {
                    // A part of a structure (a `yield`) is read in the body that holds it: there, the loop is no reader.
                    Some(owner) if target.frame && lifted(drawing, owner, target.body).is_some() => false,
                    Some(owner) if lifted(drawing, reader, drawing.placed.get(owner).map_or(source.body, |node| node.body)) != Some(owner) => {
                        lifted_cycle(drawing, &graph, &mut upstream, owner, reader)
                    }
                    _ => false,
                },
                // An output of the function: what reads it back, in the body of the function, reads the wire from then on (R-2). The value comes from
                // its node there, or from the structure that it leaves.
                (made_by, None) if target.body == 0 => readers.as_ref().is_some_and(|readers| {
                    let read = read_back.entry(target.caption.as_str()).or_insert_with(|| readers.back(target));
                    let given_by = match drawing.bodies.get(source.body).and_then(|body| body.owner) {
                        Some(owner) => lifted(drawing, owner, 0),
                        None => made_by,
                    };
                    let feeds_it = |made_by: usize| match &behind {
                        Some(reached) => reached.contains(&made_by),
                        None if read.nodes.is_empty() => false,
                        None => {
                            let reaching = upstream.entry(made_by).or_insert_with(|| graph.reaching(made_by));
                            read.nodes.iter().any(|node| reaching.contains(node))
                        }
                    };
                    (source.body == 0 && read.names.contains(source.name.as_str())) || given_by.is_some_and(feeds_it)
                }),
                _ => false,
            };
            Some(judge(drawing, &values, source, target, cycle, reading))
        })
        .collect()
}

/// What a structure would do with a wire dropped on its left edge (notation 2.6, "An outer value brought in").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entrance {
    /// The structure, by its index in [`Drawing::placed`].
    pub structure: usize,
    /// Its left edge under the header and the tabs, in hundredths: across, from the top down to the bottom.
    pub edge: (i64, i64, i64),
    /// The heights on that edge of the other squares, of the terminals of the header that go under it, and of the values that the arms bind there.
    pub taken: Vec<i64>,
    /// The arm in tabs that holds the structure, by its index in [`Drawing::arms`]: it shows only when that arm does.
    pub within: Option<usize>,
    /// Why no value comes in there, by a notch nor by a clause: the frame around does not see it, or it depends on what the structure gives.
    pub refusal: Option<Refusal>,
    pub notch: Notched,
}

/// What the value of a wire has on the left edge of a structure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Notched {
    /// No notch yet: `wire.enter` makes one.
    Not,
    /// It enters there under this name: the terminal outside of its notch, by its index in [`Drawing::ports`].
    Already(usize),
    /// Nothing there could read it: every body of the structure binds the name for itself (R-3), or the wire carries a field, which has no
    /// name to enter by.
    Refused(Refusal),
}

/// Whether `port` stands on the left edge of its structure: a square there, a terminal of its header, which an `events` of several sources has
/// under its tabs too, or a value that an arm binds.
fn stands_on_the_left(port: &Port) -> bool {
    if port.frame { !port.input } else { port.input && !port.order }
}

/// The heights of what [`stands_on_the_left`] of each structure, by the structure and its [`left_edge`]: that under the header and the tabs.
pub(crate) fn heights_on_the_left(drawing: &Drawing) -> impl Fn(usize, (i64, i64, i64)) -> Vec<i64> + use<> {
    let mut heights: HashMap<usize, Vec<i64>> = HashMap::new();
    for port in drawing.ports.iter().filter(|port| stands_on_the_left(port)) {
        if let Some(structure) = port.placed {
            heights.entry(structure).or_default().push(port.y);
        }
    }
    move |structure, (_, top, _)| heights.get(&structure).into_iter().flatten().copied().filter(|&y| y >= top).collect()
}

/// The left edge of the structure `node` under its header and its tabs, in hundredths: across, from the top down to the bottom.
pub(crate) fn left_edge(drawing: &Drawing, node: &crate::Placed) -> (i64, i64, i64) {
    let in_tabs = drawing.arms.iter().any(|arm| arm.structure == node.key);
    let top = node.y + style::frame_header() + if in_tabs { style::tab_row() } else { 0 };
    (node.x, top, node.y + node.height)
}

/// The right edge of the structure `structure`, by its index in [`Drawing::placed`], where an output can stand: under the header and the tabs,
/// in hundredths, across, from the top down to the bottom, and the heights there of what is on it, but for `output`, which slides, the terminal
/// outside of its square by its index in [`Drawing::ports`].
pub fn right_edge(drawing: &Drawing, structure: usize, output: Option<usize>) -> Option<((i64, i64, i64), Vec<i64>)> {
    let node = drawing.placed.get(structure)?;
    let (_, top, bottom) = left_edge(drawing, node);
    // Its outputs, and the `until` of a loop, the one terminal inside with none outside. What an arm yields stands before the margin.
    let of_arms = gives_by_arms(drawing, structure);
    let stands = |port: &Port| if port.frame { port.input && port.facing.is_none() && !of_arms } else { !port.input };
    let on_it = |(index, port): &(usize, &Port)| port.placed == Some(structure) && stands(port) && Some(*index) != output;
    let others = drawing.ports.iter().enumerate().filter(on_it).map(|(_, port)| port.y).filter(|&y| y >= top);
    Some(((node.x + node.width, top, bottom), others.collect()))
}

/// The error that a `match`, a `handle` or an `events` gives on the bottom line of its frame (notation 2.1), by the terminal outside of its
/// square: the first output of type `error`, a `_` too. None for a loop, whose error there is a carry.
fn error_on_the_bottom_line(drawing: &Drawing, structure: usize) -> Option<usize> {
    let error = family_key(graph::Family::ERROR);
    let is_it = |port: &Port| port.placed == Some(structure) && !port.frame && !port.input && port.family == error;
    gives_by_arms(drawing, structure).then(|| drawing.ports.iter().position(is_it)).flatten()
}

fn gives_by_arms(drawing: &Drawing, structure: usize) -> bool {
    drawing.placed.get(structure).and_then(|node| is_a_loop(drawing, node)) == Some(false)
}

/// Whether the structure `node` is a loop, by its first body; none for a node that holds none.
fn is_a_loop(drawing: &Drawing, node: &crate::Placed) -> Option<bool> {
    Some(drawing.bodies.get(*node.holds.first()?)?.looping)
}

/// Whether the output of a structure whose terminal outside is `output` is the error on the bottom line, which has no height of its own (spec 11).
pub fn stays_on_the_bottom_line(drawing: &Drawing, output: usize) -> bool {
    let structure = drawing.ports.get(output).and_then(|port| port.placed);
    structure.is_some_and(|structure| error_on_the_bottom_line(drawing, structure) == Some(output))
}

/// Whether a new output of the structure `structure` that takes the value of `end`, or gives it to that input, would be that error: the first one
/// that its arms give.
pub fn goes_on_the_bottom_line(drawing: &Drawing, structure: usize, end: &Port) -> bool {
    let is_error = end.family == family_key(graph::Family::ERROR) || type_asked(drawing, end) == "error";
    is_error && gives_by_arms(drawing, structure) && error_on_the_bottom_line(drawing, structure).is_none()
}

/// Whether `input total.k at y` and `output total.low at y` give a square of the structure `node` its height (spec 11): on a loop, and in tabs;
/// the placement chooses with the arms unfolded (notation 5.2).
pub fn takes_heights(drawing: &Drawing, node: &crate::Placed) -> bool {
    is_a_loop(drawing, node) == Some(true) || drawing.arms.iter().any(|arm| arm.structure == node.key)
}

/// Where the notch whose terminal outside is `notch`, by its index in [`Drawing::ports`], can slide: the left edge of its structure, as
/// [`Entrance::edge`] gives it, and the heights there of the others, as [`Entrance::taken`].
pub fn beside_a_notch(drawing: &Drawing, notch: usize) -> Option<((i64, i64, i64), Vec<i64>)> {
    let found = drawing.ports.get(notch)?;
    let structure = found.placed?;
    let edge = left_edge(drawing, drawing.placed.get(structure)?);
    // The terminals of its square, that inside once for each arm in tabs: another square can stand at its height, as the file writes it.
    let of_it = |port: &Port| port.y == found.y && (port.notch || !port.frame) && port.enters_as() == found.enters_as();
    let others = drawing.ports.iter().filter(|port| port.placed == Some(structure) && stands_on_the_left(port) && !of_it(port));
    Some((edge, others.map(|port| port.y).filter(|&y| y >= edge.1).collect()))
}

/// What each structure that a command names would do with a wire from the output `from`, as `wire.enter` judges it (commands.md 6.7). Those that
/// hold the value, or the notch where the wire starts, are left out: it is inside already.
pub fn entrances(drawing: &Drawing, from: usize) -> Vec<Entrance> {
    let Some(source) = drawing.ports.get(from).filter(|port| !port.input && !port.order && !port.name.is_empty()) else { return Vec::new() };
    let refused = |code: &'static str, message: String| Refusal { code, message };
    let values = Values::of(drawing);
    let made_by = values.made_by(source, &mut HashMap::new());
    let ahead = made_by.map(|node| (node, Dependencies::of(drawing).reaching(node)));
    let read = read_as(source);
    let heights = heights_on_the_left(drawing);
    // The notch of the name on each structure.
    let mut already: HashMap<usize, usize> = HashMap::new();
    for (index, port) in drawing.ports.iter().enumerate() {
        if let Some(structure) = port.placed
            && port.input
            && !port.frame
            && !port.order
            && port.name.is_empty()
            && !port.caption.is_empty()
            && port.enters_as() == source.name
        {
            already.entry(structure).or_insert(index);
        }
    }
    // A notch inside a structure is one of its bodies, whatever body binds its value.
    let entered = source.placed.filter(|_| source.notch && source.frame);
    let holds_it = |structure: usize, holds: &[usize]| {
        let start = entered.and_then(|entered| drawing.placed.get(entered)).map_or(source.body, |node| node.body);
        entered == Some(structure) || holds.iter().any(|&body| drawing.body_within(start, body))
    };
    named_structures(drawing)
        .filter(|(structure, node)| !holds_it(*structure, &node.holds))
        .map(|(structure, node)| {
            let closes = || {
                let (made_by, reaching) = ahead.as_ref()?;
                let body = drawing.placed.get(*made_by).map_or(source.body, |maker| maker.body);
                let holder = lifted(drawing, structure, body)?;
                (holder == *made_by || reaching.contains(&holder)).then(closes_a_cycle)
            };
            let refusal = match seen_from(&chain(drawing, node.body), &values, source) {
                Some(seen) => seen.err().or_else(closes),
                None => Some(of_another_arm(&source.name)),
            };
            let notch = match already.get(&structure) {
                Some(&port) => Notched::Already(port),
                None if source.notch && source.name.contains('.') => {
                    Notched::Refused(refused("params.invalid", format!("`{}` is a field: bring `{read}` in, and read its field there", source.name)))
                }
                None if node.holds.iter().all(|&body| values.hides(body, read, source)) => Notched::Refused(refused(
                    "wire.out_of_scope",
                    format!("`{}` binds `{read}` inside, which hides the value outside (R-3)", node.name),
                )),
                None => Notched::Not,
            };
            let edge = left_edge(drawing, node);
            let taken = heights(structure, edge);
            Entrance { structure, edge, taken, within: arm_around(drawing, node), refusal, notch }
        })
        .collect()
}

/// The structures that a command names, each with its index in [`Drawing::placed`].
pub(crate) fn named_structures(drawing: &Drawing) -> impl Iterator<Item = (usize, &crate::Placed)> {
    drawing.placed.iter().enumerate().filter(|(_, node)| !node.holds.is_empty() && !node.name.is_empty())
}

/// The arm in tabs that holds `node`, the nearest one, by its index in [`Drawing::arms`].
pub fn arm_around(drawing: &Drawing, node: &crate::Placed) -> Option<usize> {
    outward(drawing, node.body).find_map(|body| shown_by(drawing, body))
}

/// What an input takes, as far as its type tells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wants {
    Array,
    Single,
    /// A generic input, or one of no type yet.
    Anything,
}

/// What the input `input` takes: the type of a value that is not there yet.
pub fn wants(drawing: &Drawing, input: &Port) -> Wants {
    let ty = type_asked(drawing, input);
    if ty.starts_with('[') || (ty.is_empty() && input.is_array()) {
        Wants::Array
    } else if ty.is_empty() && input.family.is_empty() {
        Wants::Anything
    } else {
        Wants::Single
    }
}

/// The type that the input `input` asks of a value, as the drawing writes it, empty when nothing says it: for a `collect` or a `last` that gives an
/// output of the function, the one declared there, as [`refusal_of`] reads it; for the initial value of a carry, that of the carry.
pub fn type_asked<'d>(drawing: &'d Drawing, input: &'d Port) -> &'d str {
    let text = |port: &Port| port.ty.and_then(|ty| drawing.types.get(ty)).map(String::as_str).filter(|ty| !ty.is_empty());
    if let Some(declared) = given_output(drawing, input).and_then(text) {
        // A `collect` takes one element of it.
        let element = || declared.strip_prefix('[')?.strip_suffix(']');
        return if input.part.starts_with("collect ") { element().unwrap_or_default() } else { declared };
    }
    let carry = input.placed.into_iter().flat_map(|placed| carry_started(drawing, placed, input));
    std::iter::once(input).chain(carry).find_map(text).unwrap_or_default()
}

/// The terminals of the carry whose initial value is the input `port` of the structure `placed`, in its body.
pub fn carry_started<'a>(drawing: &'a Drawing, placed: usize, port: &'a Port) -> impl Iterator<Item = &'a Port> {
    drawing.ports.iter().filter(move |other| other.placed == Some(placed) && carry_of(other) == Some(port.caption.as_str()))
}

/// The carry that a terminal in the body of a structure stands for, as the drawing names its part: `s` for `carry s`.
pub fn carry_of(port: &Port) -> Option<&str> {
    port.part.strip_prefix("carry ").filter(|_| port.frame)
}

/// Why the array that a `collect` not wired yet gives does not go to `input`, as `wire.connect` refuses it; none when it goes, or can.
pub fn refusal_of_an_array(drawing: &Drawing, input: &Port) -> Option<Refusal> {
    (wants(drawing, input) == Wants::Single).then(|| Refusal {
        code: "wire.type_mismatch",
        message: format!("a `collect` gives an array, and `{}` takes a single value", input.caption_or_name()),
    })
}

/// What a structure would do with a wire drawn back from an input and dropped on its right edge: a new output, which gives that input
/// (notation 2.6, "An output asked from outside").
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Exit {
    /// The structure, by its index in [`Drawing::placed`].
    pub structure: usize,
    /// The arm in tabs that holds the structure, by its index in [`Drawing::arms`]: it shows only when that arm does.
    pub within: Option<usize>,
    /// Whether the input holds a wire or a constant, which the wire replaces.
    pub replaces: bool,
    /// Why no output of the structure goes there: the structure depends on what the input feeds, or holds the input.
    pub refusal: Option<Refusal>,
}

/// What each structure whose outputs the input `from` sees would do with a wire drawn back from it, as `wire.connect` judges one from a new
/// output of that structure. One inside a structure that the input is not in is left out: its outputs do not reach the input by themselves. So is
/// every structure for an `after:`, which takes no value.
pub fn exits(drawing: &Drawing, from: usize) -> Vec<Exit> {
    let Some(input) = drawing.ports.get(from).filter(|port| port.input && !port.order && !port.name.is_empty()) else { return Vec::new() };
    let seen = chain(drawing, input.body);
    let found: Vec<(usize, &crate::Placed)> = named_structures(drawing).filter(|(_, node)| seen.contains(&node.body)).collect();
    // The output to come: of no type yet, under a name that nothing binds.
    let to_come = |&(structure, node): &(usize, &crate::Placed)| Port {
        input: false,
        frame: false,
        placed: Some(structure),
        body: node.body,
        name: labcraft_graph::HOLE.to_owned(),
        ty: None,
        family: String::new(),
        holds: Holds::Nothing,
        ..input.clone()
    };
    let outputs: Vec<Port> = found.iter().map(to_come).collect();
    let verdicts = judged(drawing, from, None, &outputs);
    found
        .into_iter()
        .zip(verdicts)
        .filter_map(|((structure, node), verdict)| {
            let (replaces, refusal) = match verdict? {
                Verdict::Takes { replaces, .. } => (replaces, None),
                Verdict::Refused { refusal, .. } => (false, Some(refusal)),
            };
            Some(Exit { structure, within: arm_around(drawing, node), replaces, refusal })
        })
        .collect()
}

/// The arm in tabs that `body` is, by its index in [`Drawing::arms`]; none for another body.
fn shown_by(drawing: &Drawing, body: usize) -> Option<usize> {
    let owner = drawing.placed.get(drawing.bodies.get(body)?.owner?)?;
    let rank = owner.holds.iter().position(|&held| held == body)?;
    drawing.arms.iter().position(|arm| arm.arm == rank && arm.structure == owner.key)
}

/// What each input would do with a wire drawn from the inline constant of the input `from`, which becomes a named
/// constant in the body of its node (visual notation 2.6): by its index in [`Drawing::ports`], none for `from` itself and
/// for what is no input that a command wires. The named constant has no input, so it closes no cycle. Its type is not
/// judged here: a named constant takes its type at each terminal it reaches (spec 3.4), so `wire.connect` decides
/// whether the literal fits. An input that does not see the body of `from` refuses it: the constant would leave a loop
/// or an arm, which would give the structure an output (commands.md 6.7).
pub fn constant_wiring(drawing: &Drawing, from: usize) -> Vec<Option<Verdict>> {
    let Some(start) = drawing.ports.get(from) else { return vec![None; drawing.ports.len()] };
    let values = Values::of(drawing);
    // The named constant as a source: of the type of `from`, in its body, under a name that nothing binds.
    let source = Port { input: false, frame: false, order: false, name: String::new(), holds: Holds::Nothing, ..start.clone() };
    drawing
        .ports
        .iter()
        .enumerate()
        .map(|(index, port)| {
            if index == from || !port.input || port.order || port.name.is_empty() || port.placed.is_none() {
                return None;
            }
            // Seen from the input: the body of `from` or one around it.
            if !chain(drawing, port.body).contains(&start.body) {
                return Some(Verdict::Refused {
                    refusal: Refusal {
                        code: "wire.out_of_scope",
                        message: "the constant is inside a structure that this input does not see: drop it on an input that sees it".to_owned(),
                    },
                    wrong_type: false,
                });
            }
            Some(match judge(drawing, &values, &source, port, false, None) {
                // The literal takes the type of each terminal: `wire.connect` judges it.
                Verdict::Refused { wrong_type: true, .. } => {
                    Verdict::Takes { replaces: matches!(port.holds, Holds::Wire | Holds::Constant(_)), exits: Vec::new() }
                }
                verdict => verdict,
            })
        })
        .collect()
}

/// The values of a drawing that a name gives in each body: the ports where a wire starts, notches left out, by body and
/// name. The names of the lines that draw no node have no port: [`Values::made_by`] and [`Values::hides`] ask the drawing for them.
pub(crate) struct Values<'a> {
    drawing: &'a Drawing,
    by_name: HashMap<(usize, &'a str), Vec<&'a Port>>,
}

impl<'a> Values<'a> {
    pub(crate) fn of(drawing: &'a Drawing) -> Values<'a> {
        let mut by_name: HashMap<(usize, &str), Vec<&Port>> = HashMap::new();
        for port in drawing.ports.iter().filter(|port| !port.input && !port.notch && !port.name.is_empty()) {
            by_name.entry((port.body, port.name.as_str())).or_default().push(port);
        }
        Values { drawing, by_name }
    }

    /// The node that makes the value a wire from `source` carries, by its index in [`Drawing::placed`]: its own node,
    /// or for an outer value read inside a structure, the node of that value, also through the lines of its body that name a
    /// wire or a field (`n = s.low`); none for an input of the function, a carry, an `in` clause, a pattern, or a line that reads
    /// a value of a body around. `known`: the node of each name already followed, by body, so that the notches of one chain of
    /// names follow the chain once.
    fn made_by(&self, source: &'a Port, known: &mut HashMap<(usize, &'a str), Option<usize>>) -> Option<usize> {
        if !source.frame {
            return source.placed;
        }
        // The names stop at this body: a node of a body around feeds the structure that holds this one, by which `wiring_as` judges the wire.
        let body = source.body;
        let lines = self.drawing.bodies.get(body).map(|found| &found.undrawn_names);
        let (mut name, mut followed) = (value_of(&source.name), Vec::new());
        let made = loop {
            if let Some(&made) = known.get(&(body, name)) {
                break made;
            }
            // None until the end of the chain is found: names that read one another in a ring, in a file with an error, have no node.
            known.insert((body, name), None);
            followed.push(name);
            // A port comes before a line: a name that is an input and an output of the function reads the input (R-2).
            if let Some(ports) = self.by_name.get(&(body, name)) {
                break ports.iter().find(|port| !port.frame).and_then(|port| port.placed);
            }
            match lines.and_then(|lines| lines.get(name)) {
                Some((shown, _)) => name = value_of(shown),
                None => break None,
            }
        };
        known.extend(followed.into_iter().map(|name| ((body, name), made)));
        made
    }

    /// Whether `body` binds the name for a value other than `source` (R-3), by a port or by a line that draws no node.
    fn hides(&self, body: usize, name: &str, source: &Port) -> bool {
        let others = self.by_name.get(&(body, name)).into_iter().flatten().copied().filter(|port| !std::ptr::eq(*port, source));
        self.drawing.binds(body, name, others)
    }
}

/// What reads an output of the function back (R-2), in the body of the function: once a wire ends at the output, it reads the value of that wire.
#[derive(Default)]
struct ReadBack<'d> {
    /// The names that lines give the output, one after another (`k = z`, `m = k`).
    names: HashSet<&'d str>,
    /// The nodes that read the output by its name or by one of these, themselves or in a body that they hold.
    nodes: Vec<usize>,
}

/// What reads a name: a port of a node or of the frame of a structure, by that node, or the line of the body of the function that gives a second
/// name.
#[derive(Clone, Copy)]
enum Reader<'d> {
    Node(usize),
    Line(&'d str),
}

/// The reads of a drawing by the name that they read, each with its body: what [`Readers::back`] follows.
struct Readers<'d> {
    drawing: &'d Drawing,
    names: Names<'d>,
    by_name: HashMap<&'d str, Vec<(usize, Reader<'d>)>>,
}

impl<'d> Readers<'d> {
    fn of(drawing: &'d Drawing) -> Readers<'d> {
        let names = Names::of(drawing);
        let mut by_name: HashMap<&str, Vec<(usize, Reader<'_>)>> = HashMap::new();
        for read in inputs(drawing).into_iter().chain(waits(drawing, &names)) {
            if let Some(node) = read.port.and_then(|port| drawing.ports.get(port)).and_then(|port| port.placed) {
                by_name.entry(read.name).or_default().push((read.body, Reader::Node(node)));
            }
        }
        for (body, found) in drawing.bodies.iter().enumerate() {
            for (name, (shown, _)) in &found.undrawn_names {
                by_name.entry(value_of(shown)).or_default().push((body, found.owner.map_or(Reader::Line(name), Reader::Node)));
            }
        }
        Readers { drawing, names, by_name }
    }

    /// What reads `output`, an output of the function, back. Nothing when a node or a field gives the output: that value takes back a name of its
    /// own when a wire replaces it, and its readers follow (notation 2.4).
    fn back(&self, output: &'d Port) -> ReadBack<'d> {
        let name = output.caption.as_str();
        let line = self.drawing.bodies.first().and_then(|body| body.undrawn_names.get(name));
        let read_back = match self.names.source(0, name) {
            Some(Source::Line(_)) => line.is_some_and(|(shown, _)| !shown.contains('.')),
            Some(_) => false,
            // Nothing gives the output yet.
            None => output.holds != Holds::Wire,
        };
        let mut found = ReadBack::default();
        let mut pending = if read_back { vec![name] } else { Vec::new() };
        while let Some(name) = pending.pop() {
            for &(body, reader) in self.by_name.get(name).into_iter().flatten() {
                // A name bound in a body between hides the output (R-3).
                if !matches!(self.names.source(body, name), Some(Source::Line(0)) | None) {
                    continue;
                }
                match reader {
                    Reader::Node(node) => found.nodes.extend(lifted(self.drawing, node, 0)),
                    // The line of another output that has the name of an input gives no name: reading it reads the input (R-2).
                    Reader::Line(second) if second == output.caption || self.names.source(0, second) != Some(Source::Line(0)) => {}
                    Reader::Line(second) => {
                        if found.names.insert(second) {
                            pending.push(second);
                        }
                    }
                }
            }
        }
        found
    }
}

/// A wire from `source` to `target`, judged in the order of `wire.connect`: whether a field goes there, the scope, the cycle, what the input holds,
/// the type.
fn judge(drawing: &Drawing, values: &Values<'_>, source: &Port, target: &Port, cycle: bool, field: Option<&FieldOf>) -> Verdict {
    let refused = |code: &'static str, message: String| Verdict::Refused { refusal: Refusal { code, message }, wrong_type: false };
    if source.notch && source.name.contains('.') && !takes_field(target) {
        let message = format!("a field goes to an input of a node or of a structure: `{}` takes a value itself (commands.md 6.7)", target.name);
        return refused("params.invalid", message);
    }
    if !target.never.is_empty() {
        return refused("params.invalid", target.never.clone());
    }
    let exits = match out_of_scope(drawing, values, source, target) {
        Ok(exits) => exits,
        Err(refusal) => return Verdict::Refused { refusal, wrong_type: false },
    };
    // An order wire does not leave a structure (R-17).
    if target.order && !exits.is_empty() {
        return refused("wire.out_of_scope", format!("`{}` is inside a loop: an order wire does not leave a structure (R-17)", source.name));
    }
    if cycle {
        return Verdict::Refused { refusal: closes_a_cycle(), wrong_type: false };
    }
    let replaces = matches!(target.holds, Holds::Wire | Holds::Constant(_)) && !target.order;
    // Out of loops, the type is that of the passages, which the editor chooses: `passage_refusal` judges it then.
    if !exits.is_empty() {
        return Verdict::Takes { replaces, exits };
    }
    // A field is judged by its own type (commands.md 9.11).
    let carried = field.map_or((source.ty, source.family.as_str()), |field| (field.ty, field.family.as_str()));
    if let Some(refusal) = refusal_of(drawing, carried, target, 0) {
        return Verdict::Refused { refusal, wrong_type: true };
    }
    Verdict::Takes { replaces, exits }
}

/// Whether a value of `source`, put in an array `collects` times by the loops it leaves (a carry keeps its type, spec
/// 6.2), is of a type that `target` does not take: the refusal `wire.connect` gives, `wire.type_mismatch`.
pub fn passage_refusal(drawing: &Drawing, source: &Port, target: &Port, collects: usize) -> Option<Refusal> {
    refusal_of(drawing, (source.ty, &source.family), target, collects)
}

/// [`passage_refusal`] of a value of the type `ty` and the family `family`, as [`Port::ty`] and [`Port::family`] give
/// them: a value, or a field of it (notation 2.7, "A field of a struct").
pub fn refusal_of(drawing: &Drawing, (ty, family): (Option<usize>, &str), target: &Port, collects: usize) -> Option<Refusal> {
    let text = |ty: Option<usize>| ty.and_then(|ty| drawing.types.get(ty)).cloned().unwrap_or_default();
    let found = text(ty);
    // A `collect` or a `last` that gives an output of the function: its type is declared, that of the array for a `collect`.
    let declared = given_output(drawing, target).and_then(|output| output.ty);
    let (expected, collects) = match declared {
        Some(_) => (declared, collects + usize::from(target.part.starts_with("collect "))),
        None => (target.ty, collects),
    };
    let arrayed = |inner: &str| format!("{}{inner}{}", "[".repeat(collects), "]".repeat(collects));
    let wrong = match (ty, expected) {
        _ if target.order => None,
        // In an array, a wire keeps its type (spec 6.2): an `[i32]` is no `[f64]`. One type, however the two spell its units (spec 3.3).
        (Some(_), Some(expected)) if collects > 0 => {
            let expected = text(Some(expected));
            (with_named_units(&arrayed(&found)) != with_named_units(&expected)).then_some(expected)
        }
        (Some(found), Some(expected)) => {
            let fits = match (drawing.type_keys.get(found), drawing.type_keys.get(expected)) {
                // Two inputs of one type variable meet (spec 3.4).
                (Some(found), Some(expected)) if target.meets => found.meets(expected, target.bound),
                (Some(found), Some(expected)) => matches!(found.fit(expected), Fit::Same | Fit::Coerce),
                _ => true,
            };
            (!fits).then(|| text(Some(expected)))
        }
        // A parameter of a primitive takes one family, whatever its unit.
        (_, None) if !target.family.is_empty() && !family.is_empty() => {
            let family = match family.rsplit_once('/') {
                Some((base, dimensions)) if collects > 0 => {
                    format!("{base}/{}", dimensions.parse::<usize>().unwrap_or_default().saturating_add(collects))
                }
                _ => family.to_owned(),
            };
            (!family_fits(&family, &target.family)).then(|| family_text(&target.family))
        }
        _ => None,
    };
    let expected = wrong?;
    let found = if collects > 0 && !found.is_empty() { arrayed(&found) } else { found };
    let message =
        if found.is_empty() { format!("the value does not go to `{expected}`") } else { format!("`{found}` where `{expected}` is expected") };
    Some(Refusal { code: "wire.type_mismatch", message })
}

/// The output of the function that the `collect` or the `last` `target` gives: that of its name, when its loop is in the body of the
/// function; in a frame inside, that name is another value.
fn given_output<'d>(drawing: &'d Drawing, target: &Port) -> Option<&'d Port> {
    let name = target.part.strip_prefix("collect ").or_else(|| target.part.strip_prefix("last "))?;
    drawing.placed.get(target.placed?).filter(|structure| structure.body == 0)?;
    drawing.ports.iter().find(|port| port.frame && port.input && port.placed.is_none() && port.name.strip_prefix("output ") == Some(name))
}

/// What the input holds, for the refusal of a drop that would replace it without the modifier (notation 2.4).
pub fn occupied(port: &Port) -> Refusal {
    let held = match &port.holds {
        Holds::Constant(constant) => constant.clone(),
        _ => port.value.clone(),
    };
    Refusal { code: "wire.occupied", message: format!("`{}` already holds `{held}`: hold Alt to replace it", port.caption_or_name()) }
}

impl Port {
    /// For the input of a structure where an outer value enters, the name that enters there, by which `layout` names its notch (spec 11).
    pub fn enters_as(&self) -> &str {
        if self.second_name.is_empty() { &self.caption } else { &self.second_name }
    }

    /// Whether it gives an array, by its family.
    pub fn is_array(&self) -> bool {
        dimensions_of(&self.family) > 0
    }

    /// How a message names it: its name in its node, else the name a command gives it.
    pub fn caption_or_name(&self) -> &str {
        if self.caption.is_empty() { &self.name } else { &self.caption }
    }
}

/// Whether a body sees the value of `source`, of its own body or of one around it, `chain` being the body and those around it. A body between
/// the two that binds the name for itself hides the value (R-3): a carry, a clause, a pattern, a line. None when the value is in none of them.
fn seen_from(chain: &[usize], values: &Values<'_>, source: &Port) -> Option<Result<(), Refusal>> {
    let at = chain.iter().position(|&body| body == source.body)?;
    let read = read_as(source);
    let hidden = chain.iter().take(at).any(|&body| values.hides(body, read, source));
    let refusal =
        || Refusal { code: "wire.out_of_scope", message: format!("`{read}` cannot be seen from there: a value of the same name hides it (R-3)") };
    Some(if hidden { Err(refusal()) } else { Ok(()) })
}

/// Why `body` cannot read the value of `source` by its name, where it is in scope: a value of the same name hides it (R-3).
pub(crate) fn judge_hidden(drawing: &Drawing, values: &Values<'_>, source: &Port, body: usize) -> Option<Refusal> {
    seen_from(&chain(drawing, body), values, source)?.err()
}

/// The name by which a body reads `source`: a notch shows a path (`step.low`), which is read by its first name; `node.output` is no path.
fn read_as(source: &Port) -> &str {
    if source.notch { value_of(&source.name) } else { &source.name }
}

fn of_another_arm(value: &str) -> Refusal {
    Refusal { code: "wire.out_of_scope", message: format!("`{value}` cannot be seen from there: it is a value of another arm or structure") }
}

fn closes_a_cycle() -> Refusal {
    Refusal { code: "wire.cycle", message: "it would close a cycle: a value comes back only through a carry (spec 6.2)".to_owned() }
}

/// A value the reader cannot see: of another arm or structure (commands.md 6.7). Otherwise the loops that the wire leaves,
/// from the inside out, each of which takes the value out (`through`); none for a value that the reader sees.
fn out_of_scope(drawing: &Drawing, values: &Values<'_>, source: &Port, target: &Port) -> Result<Vec<usize>, Refusal> {
    let chain = |body: usize| chain(drawing, body);
    let value = &source.name;
    let of_target = chain(target.body);
    if let Some(seen) = seen_from(&of_target, values, source) {
        return seen.map(|()| Vec::new());
    }
    let of_source = chain(source.body);
    // Deeper than the reader, or in a structure beside the one that holds it, through arms only: each structure between
    // the value and the body that both see gives it as a new output (commands.md 6.7).
    if let Some(at) = of_source.iter().position(|body| of_target.contains(body))
        && at > 0
    {
        // Out of a loop, each loop takes the value out (decision of the owner, 2026-11-18).
        let exits: Vec<usize> =
            of_source.iter().take(at).copied().filter(|&body| drawing.bodies.get(body).is_some_and(|found| found.looping)).collect();
        // Out to the structure that holds it, or into one of its other arms: the structure would read its own output.
        let lifted: Vec<Option<usize>> = of_source.iter().take(at).map(|&body| drawing.bodies.get(body).and_then(|found| found.owner)).collect();
        let reads_it = |body: &usize| lifted.contains(&drawing.bodies.get(*body).and_then(|found| found.owner));
        let own = (lifted.contains(&target.placed) && !target.frame) || of_target.iter().any(reads_it);
        if own {
            return Err(Refusal {
                code: "wire.cycle",
                message: format!(
                    "a wire from `{value}` to `{}` would close a cycle: a value comes back only through a carry (spec 6.2)",
                    if target.name.is_empty() { "_" } else { target.name.as_str() }
                ),
            });
        }
        return Ok(exits);
    }
    Err(of_another_arm(value))
}

/// A body and those around it, from the inside out, up to the body of the function.
pub(crate) fn outward(drawing: &Drawing, body: usize) -> impl Iterator<Item = usize> {
    // No more than there are bodies, for the bodies of a drawing that hold one another, which no file gives.
    std::iter::successors(Some(body), |&at| around(drawing, at)).take(drawing.bodies.len())
}

/// [`outward`], kept.
pub(crate) fn chain(drawing: &Drawing, body: usize) -> Vec<usize> {
    outward(drawing, body).collect()
}

/// The body that holds the structure of `body`; none for the body of the function.
pub(crate) fn around(drawing: &Drawing, body: usize) -> Option<usize> {
    #[cfg(test)]
    BODIES_LEFT.with(|count| count.set(count.get() + 1));
    drawing.placed.get(drawing.bodies.get(body)?.owner?).map(|structure| structure.body)
}

#[cfg(test)]
thread_local! {
    /// How many times the thread of a test went from a body to the one around, which is what a walk of nested bodies costs.
    pub(crate) static BODIES_LEFT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many points the searches for a cycle of a drag visited in that thread (`crate::reframing`).
    pub(crate) static POINTS_VISITED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Whether a wire from `made_by`, deeper than `reader`, closes a cycle once the structures around `made_by` give its value
/// in the body where `reader`, or the structure that holds it, is: that structure reads, deep, what `reader` makes.
fn lifted_cycle(drawing: &Drawing, graph: &Dependencies, upstream: &mut HashMap<usize, HashSet<usize>>, made_by: usize, reader: usize) -> bool {
    let mut body = drawing.placed.get(reader).map(|node| node.body);
    let mut seen = 0;
    while let Some(at) = body {
        if let Some(outer) = lifted(drawing, made_by, at) {
            let Some(holder) = lifted(drawing, reader, at) else { return false };
            return holder == outer || upstream.entry(outer).or_insert_with(|| graph.reaching(outer)).contains(&holder);
        }
        body = drawing.bodies.get(at).and_then(|found| found.owner).and_then(|owner| drawing.placed.get(owner)).map(|node| node.body);
        seen += 1;
        if seen > drawing.bodies.len() {
            return false;
        }
    }
    false
}

/// The node of the body `body` that holds `placed`: itself, or the structure around it there.
fn lifted(drawing: &Drawing, placed: usize, body: usize) -> Option<usize> {
    let mut at = placed;
    let mut seen = 0;
    loop {
        let node = drawing.placed.get(at)?;
        if node.body == body {
            return Some(at);
        }
        at = drawing.bodies.get(node.body)?.owner?;
        seen += 1;
        if seen > drawing.placed.len() {
            return None;
        }
    }
}

/// What depends on what, between the nodes of one body, a structure standing for what it holds: the wires of the
/// drawing, order wires included, and the waits that no wire shows.
struct Dependencies {
    /// By node, the nodes of its body that read it.
    readers: Vec<Vec<usize>>,
    /// By node, the nodes of its body that it reads.
    sources: Vec<Vec<usize>>,
}

impl Dependencies {
    fn of(drawing: &Drawing) -> Dependencies {
        let count = drawing.placed.len();
        let keys: HashMap<&str, usize> = drawing.placed.iter().enumerate().map(|(at, placed)| (placed.key.as_str(), at)).collect();
        let mut readers = vec![Vec::new(); count];
        let mut sources = vec![Vec::new(); count];
        for wire in drawing.groups.iter().filter_map(|group| group.wire.as_ref()) {
            let Some(&from) = wire.from_node.as_deref().and_then(|key| keys.get(key)) else { continue };
            let Some(body) = drawing.placed.get(from).map(|placed| placed.body) else { continue };
            for to in wire.to_nodes.iter().filter_map(|key| keys.get(key.as_str())) {
                if let Some(to) = lifted(drawing, *to, body).filter(|&to| to != from) {
                    if let Some(list) = readers.get_mut(from) {
                        list.push(to);
                    }
                    if let Some(list) = sources.get_mut(to) {
                        list.push(from);
                    }
                }
            }
        }
        for wait in &drawing.waits_outside {
            let holder = drawing.placed.get(wait.waited).and_then(|waited| lifted(drawing, wait.waiter, waited.body));
            if let Some(holder) = holder.filter(|&holder| holder != wait.waited) {
                if let Some(list) = readers.get_mut(wait.waited) {
                    list.push(holder);
                }
                if let Some(list) = sources.get_mut(holder) {
                    list.push(wait.waited);
                }
            }
        }
        Dependencies { readers, sources }
    }

    /// The nodes from which `node` is reached, itself included: a wire from `node` into one of them closes a cycle.
    fn reaching(&self, node: usize) -> HashSet<usize> {
        walk(&self.sources, [node])
    }

    /// The nodes that `node` reaches, and those that each structure around it reaches, themselves included: a wire into
    /// `node` from one of them closes a cycle.
    fn reached(&self, drawing: &Drawing, node: usize) -> HashSet<usize> {
        let mut starts = vec![node];
        let mut at = node;
        while let Some(owner) = drawing.placed.get(at).and_then(|placed| drawing.bodies.get(placed.body)).and_then(|body| body.owner)
            && !starts.contains(&owner)
        {
            starts.push(owner);
            at = owner;
        }
        walk(&self.readers, starts)
    }
}

fn walk(next: &[Vec<usize>], starts: impl IntoIterator<Item = usize>) -> HashSet<usize> {
    let mut seen = HashSet::new();
    let mut pending: VecDeque<usize> = starts.into_iter().collect();
    while let Some(at) = pending.pop_front() {
        if seen.insert(at) {
            pending.extend(next.get(at).into_iter().flatten().copied());
        }
    }
    seen
}

/// The owner of each body, whether it loops, and the patterns of an arm, for [`crate::BodyDrawn`].
pub(crate) fn owners(graph: &Graph<'_>, placed_of: &[Option<usize>]) -> Vec<Owner> {
    graph
        .bodies
        .iter()
        .map(|body| {
            let owner = body.owner.and_then(|owner| placed_of.get(owner).copied().flatten());
            let structure = body.owner.and_then(|owner| graph.nodes.get(owner)).and_then(|node| match &node.kind {
                Kind::Structure(structure) => Some(structure),
                _ => None,
            });
            let looping = structure.is_some_and(|structure| matches!(structure.kind, StructureKind::Loop | StructureKind::For));
            let each = structure.is_some_and(|structure| structure.kind == StructureKind::For);
            let parallel = structure.is_some_and(|structure| structure.parallel);
            let continue_on_error = structure.is_some_and(|structure| structure.kind == StructureKind::Loop && structure.badge.is_some());
            let events = structure.is_some_and(|structure| structure.kind == StructureKind::Events);
            let handle = structure.is_some_and(|structure| structure.kind == StructureKind::Handle);
            let arm = if body.arm.is_some() { body.traced.clone() } else { String::new() };
            Owner { owner, looping, each, parallel, continue_on_error, events, handle, arm }
        })
        .collect()
}

/// What holds a body, for [`crate::BodyDrawn`].
pub(crate) struct Owner {
    pub owner: Option<usize>,
    pub looping: bool,
    pub each: bool,
    pub parallel: bool,
    pub continue_on_error: bool,
    pub events: bool,
    pub handle: bool,
    pub arm: String,
}
