//! Pass 6 (`docs/architecture.md`, section 5): the `panel`, `layout`, `terminals`, `outline` and `icon` sections of a function (spec 10, 11, 11.2,
//! 11.4, 11.1).
//!
//! A `layout` entry is matched against the wires of the function, as the diagram draws them: a wire carries a value to an input of a
//! node, and a value from outside a structure crosses each edge on its way, one wire per frame, each with its own route. The entries wait
//! for the errors of the function, as the warnings of pass 5 do: a name with a mistake reads nothing, and its wire would seem to be missing.
//! An entry that several wires match is kept for the drawing all the same, without a word: a mistake elsewhere takes none of them away.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use labcraft_format::{coordinate_value, signed_coordinate};
use labcraft_graph::{
    Arg, Body, CONTAINER_WORDS, Call, Clause, ClauseKind, Function, Id, Layout, LayoutItem, LayoutKind, NodeRef, Numeral, NumeralKind, Operand,
    OrderRef, Panel, PanelDirection, Pattern, Point, Rhs, Signature, Statement, StatementKind, Target as Line, Terminal as Entry, TerminalRef,
};
use labcraft_types::{Code, Diagnostic, Fix, Interner, Name, Related, Report, Ty, Wire as Source, cut_text, panel};

use super::super::{Pass, Scope};
use super::Context;
use crate::load::at;
use crate::passed_in::holds_wire;
use crate::primitives::PrimitiveLibrary;
use crate::resolved::{Meaning, PlacedNotch, Resolved, Terminal};

mod arguments;
mod icon;
mod notches;
mod outputs;

pub use icon::{ICON_GRIDS, ICON_STROKE, ICON_WIDTHS, MAX_ICON_SHAPES, PathSegment, icon_box, icon_grid, icon_refused, icon_width, path_segments};
use notches::Notch;
use outputs::Output;
#[cfg(test)]
mod tests;

const NONE: u32 = u32::MAX;

/// The work allowed on matching entries to wires, by entry and wire and at least `MIN_WORK`, as in pass 5.
const WORK_PER_ITEM: u64 = 64;
const MIN_WORK: u64 = 1 << 24;

/// The most wires that the entries of a function can ask for, by item of its file and at least `MIN_WIRES`: a value read deep in nested
/// structures crosses each edge on its way, so a file built for it would ask for its size times its depth.
const WIRES_PER_PLACE: usize = 1;
const MIN_WIRES: usize = 1 << 18;

/// What only this pass says: the programs that test the other passes are written for what those judge.
#[cfg(test)]
pub(in crate::declare) fn only_this_pass(code: Code) -> bool {
    matches!(
        code,
        Code::Lc5001
            | Code::Lc5002
            | Code::Lc5003
            | Code::Lc5004
            | Code::Lc5005
            | Code::Lc5006
            | Code::Lc5007
            | Code::Lc5008
            | Code::Lc5009
            | Code::Lc5014
            | Code::Lc5015
            | Code::Lc5016
            | Code::Lc5017
            | Code::Lc5018
            | Code::Lc5019
            | Code::Lc5020
            // Pass 5 also says it, of a `format:` against the type of its element.
            | Code::Lc5021
            | Code::Lc5022
            | Code::Lc5025
            | Code::Lc5026
    )
}

/// Judges the sections of one function, or of an `extern`, which has no diagram. `sources`: where the value of each open
/// wire starts, as pass 5 knows it. `resolved` learns which `wire` entries name no wire, or several.
#[allow(clippy::too_many_arguments)]
pub(super) fn judge_sections<'a>(
    pass: &mut Pass<'a>,
    context: &Context<'_, 'a>,
    scope: Scope<'a>,
    resolved: &mut Resolved,
    name: Name,
    signature: &'a Signature,
    function: Option<&'a Function>,
    sources: &HashMap<Name, String>,
) {
    // Before anything this pass says: its own errors are not the mistakes of the function. Those of its signature were said before
    // its body, so they count apart, as in pass 5.
    let faulty = context.declared.get(scope.library).and_then(|library| library.functions.get(&name)).is_none_or(|declared| declared.faulty);
    let clean = !faulty && pass.reports.get(scope.library).map_or(0, Report::errors) == pass.function_errors;
    let mut sections = Sections { pass, scope, resolved, clean };
    let file = &scope.model.file;
    if let Some(panel) = &file.panel {
        sections.panel(panel, signature);
    }
    if let Some(layout) = &file.layout {
        sections.coordinates(layout);
        let bound = function.map_or_else(HashMap::new, |function| bound_by(layout, function));
        if function.is_some() {
            sections.elements(layout, file.panel.as_ref());
            sections.open_wires(layout, &bound, sources);
        }
        // What each notch names is kept for the drawing, in a function with an error too.
        let notches = function.and_then(|function| notches::notches(layout, function, sections.resolved));
        let notches_left_out = function.is_some() && notches.is_none();
        sections.pass.cut_short |= clean && notches_left_out;
        let notches: HashMap<Id, Notch> = notches.into_iter().flatten().collect();
        for (item, notch) in &notches {
            match *notch {
                Notch::Found(notch) => sections.resolved.set_notch(*item, notch),
                Notch::Cycle => sections.resolved.set_notch_in_a_cycle(*item),
                _ => {}
            }
        }
        // So is what each output names.
        let is_error = |id: Id| matches!(sections.pass.table.get(sections.resolved.ty(id)), Ty::ErrorValue);
        let outputs = function.map_or_else(Vec::new, |function| outputs::outputs(layout, function, sections.resolved, is_error));
        let outputs: HashMap<Id, Output> = outputs.into_iter().collect();
        for (item, output) in &outputs {
            match *output {
                Output::Found(output) => sections.resolved.set_output(*item, output),
                Output::BottomError => sections.resolved.set_bottom_error(*item),
                _ => {}
            }
        }
        match function {
            None => sections.no_diagram(layout),
            Some(function) if clean || layout.items.iter().any(|item| matches!(item.kind, LayoutKind::Wire { .. })) => {
                let mut mentioned = HashSet::new();
                for item in &layout.items {
                    if let LayoutKind::Wire { from, to, .. } = &item.kind {
                        mentioned.insert((from.node.name, from.node.is_label));
                        // An input can bear the name of a value from outside, which crosses there.
                        if let Some(input) = to.terminal.and_then(Entry::name) {
                            mentioned.insert((input, false));
                        }
                    }
                }
                let limit = scope.model.source_map.len().saturating_mul(WIRES_PER_PLACE).max(MIN_WIRES);
                let mut wires = Wires::of(function, signature, sections.resolved, context, &mentioned, limit);
                // Without the wires that the notches add, an entry of one would seem to name none.
                wires.overflow |= notches_left_out;
                if clean {
                    sections.pass.cut_short |= wires.overflow;
                    let sized = sized_nodes(layout, function, sections.resolved);
                    sections.layout(layout, &wires, signature, (&sized, &bound), (&notches, &outputs));
                } else {
                    sections.ambiguous_wires(layout, &wires);
                }
            }
            Some(_) => {}
        }
    }
    if let Some(terminals) = &file.terminals {
        let inputs: Vec<Name> = signature.params.iter().map(|param| param.name).collect();
        let outputs: Vec<Name> = signature.outputs.iter().map(|output| output.name).collect();
        let (section, problems) = labcraft_format::block::read(terminals, &inputs, &outputs, sections.names());
        for (code, message, id) in problems {
            sections.say(code, message, id, Vec::new());
        }
        // Spec 11.2 / #254: a variadic parameter on the top or bottom side is a warning and goes back to the left.
        let variadic: HashSet<Name> = signature.params.iter().filter(|param| param.variadic).map(|param| param.name).collect();
        for line in &section.lines {
            if line.side.horizontal() && !line.terminal.output && variadic.contains(&line.terminal.name) {
                let shown = sections.text(line.terminal.name);
                let side = line.side.word();
                sections.say(
                    Code::Lc5014,
                    format!("the variadic parameter `{shown}` cannot go on the `{side}` side, so it goes back to the left (11.2)"),
                    line.id,
                    Vec::new(),
                );
            }
        }
        // A side that grows is judged at every size that the block takes, once every body is resolved (`outlines`).
    }
    if let Some(outline) = &file.outline {
        let (_, problems) = crate::outline::read(outline, sections.names());
        for (code, message, id) in problems {
            sections.say(code, message, id, Vec::new());
        }
        // Its geometry, at every size that the block takes, once every body is resolved (`outlines`).
    }
    if let Some(icon) = &file.icon {
        icon::judge(&mut sections, icon);
    }
}

struct Sections<'p, 'a> {
    pass: &'p mut Pass<'a>,
    scope: Scope<'a>,
    resolved: &'p mut Resolved,
    /// The function has no error, so the entries say what they name.
    clean: bool,
}

impl<'a> Sections<'_, 'a> {
    fn names(&self) -> &'a Interner {
        self.pass.names
    }

    fn text(&self, name: Name) -> String {
        cut_text(self.pass.names.resolve(name)).into_owned()
    }

    fn say(&mut self, code: Code, message: String, id: Id, related: Vec<Related>) {
        let mut diagnostic = self.diagnostic(code, message, id);
        diagnostic.related = related;
        self.pass.push(self.scope.library, diagnostic);
    }

    fn say_with_fixes(&mut self, code: Code, message: String, id: Id, fixes: Vec<Fix>) {
        let mut diagnostic = self.diagnostic(code, message, id);
        diagnostic.fixes = fixes;
        self.pass.push(self.scope.library, diagnostic);
    }

    fn diagnostic(&self, code: Code, message: String, id: Id) -> Diagnostic {
        let mut diagnostic = at(code, message, &self.scope.file.shown, &self.scope.model.source_map, id);
        diagnostic.function = self.scope.function.map(|name| cut_text(name).into_owned());
        diagnostic
    }

    fn here(&self, message: String, id: Id) -> Related {
        Related { message, file: self.scope.file.shown.clone(), span: self.scope.model.source_map.span(id) }
    }

    // The terminals of the block (11.2).

    // The panel (10).

    fn panel(&mut self, panel: &'a Panel, signature: &'a Signature) {
        let inputs: HashSet<Name> = signature.params.iter().filter(|param| !param.element).map(|param| param.name).collect();
        let outputs: HashSet<Name> = signature.outputs.iter().map(|output| output.name).collect();
        // An element parameter names the element of the caller (10.1).
        let passed: HashMap<Name, Id> = signature.params.iter().filter(|param| param.element).map(|param| (param.name, param.id)).collect();
        let mut first: HashMap<Name, Id> = HashMap::with_capacity(panel.items.len());
        // Made once: a file can hold millions of elements of an unknown kind.
        let kinds = panel::names().map(|name| format!("`{name}`")).collect::<Vec<_>>().join(", ");
        for item in &panel.items {
            let element = self.text(item.name);
            // Each item is judged on its own as well: which one comes second depends on their order, which `fmt` changes.
            if let Some(earlier) = first.get(&item.name).copied() {
                let related = vec![self.here(format!("`{element}` is first declared here"), earlier)];
                self.say(Code::Lc5001, format!("the panel element `{element}` is declared twice: one element, one name (10)"), item.id, related);
            } else if let Some(parameter) = passed.get(&item.name).copied() {
                let related = vec![self.here(format!("`{element}` is an element parameter here"), parameter)];
                let message =
                    format!("the panel element `{element}` has the name of an element parameter of its function: one element, one name (10.1)");
                self.say(Code::Lc5001, message, item.id, related);
            } else {
                first.insert(item.name, item.id);
            }
            let (input, output) = (inputs.contains(&item.name), outputs.contains(&item.name));
            match item.direction {
                PanelDirection::Control if output && !input => {
                    let message = format!(
                        "`{element}` is an output of the function, so its element is an `indicator`: a `control` gives a value to the function (10)"
                    );
                    self.say(Code::Lc5002, message, item.id, Vec::new());
                }
                PanelDirection::Indicator if input && !output => {
                    let message =
                        format!("`{element}` is an input of the function, so its element is a `control`: an `indicator` shows what it gives (10)");
                    self.say(Code::Lc5002, message, item.id, Vec::new());
                }
                PanelDirection::Control | PanelDirection::Indicator => {}
            }
            let Some(kind) = panel::kind(self.names().resolve(item.kind)) else {
                // It takes any argument: a later release, or a library, may give it some (decision of the owner, 2026-12-04).
                let kind = self.text(item.kind);
                let message = format!("`{kind}` is not a panel kind, so `{element}` has no widget: the kinds are {kinds} (10)");
                self.say(Code::Lc5003, message, item.id, Vec::new());
                continue;
            };
            let control = item.direction == PanelDirection::Control;
            if !kind.takes_direction(control) {
                let (is, other) = if control { ("control", "indicator") } else { ("indicator", "control") };
                // The element of an input or an output has its direction from the signature (`LC5002`).
                let way = if input || output { String::new() } else { format!("make it an `{other}`, or ") };
                let message = format!("a `{}` is no {is}, so `{element}` cannot be one: {way}choose a kind that a {is} takes (10)", kind.name);
                self.say(Code::Lc5020, message, item.id, Vec::new());
            }
            self.panel_arguments(item, kind);
        }
    }

    // The layout (11).

    /// `LC5005`: whatever names the entries hold, a coordinate is an integer in the range.
    fn coordinates(&mut self, layout: &'a Layout) {
        for item in &layout.items {
            let points = match &item.kind {
                LayoutKind::Terminal { y, .. } | LayoutKind::Notch { y, .. } | LayoutKind::Output { y, .. } => {
                    self.coordinate(*y, item.id);
                    continue;
                }
                LayoutKind::Frame { size, .. } => std::slice::from_ref(size),
                LayoutKind::Node { at, size, .. } => {
                    self.size(size.as_ref(), "a constant", "11");
                    at.as_slice()
                }
                LayoutKind::Wire { via, .. } => via.as_slice(),
                LayoutKind::OpenWire { via, at, .. } => {
                    for numeral in [at.x, at.y] {
                        self.coordinate(numeral, at.id);
                    }
                    via.as_slice()
                }
                LayoutKind::Element { at, size, .. } => {
                    self.size(size.as_ref(), "an element", "11.5");
                    std::slice::from_ref(at)
                }
                LayoutKind::Container { text } => {
                    let word = CONTAINER_WORDS.into_iter().find(|word| text.starts_with(word)).unwrap_or_default();
                    let message = format!(
                        "`{word}` is kept for the containers of the panel, which come after 0.6.0: place each element with its own `element` entry for now (11.5)"
                    );
                    self.say(Code::Lc4006, message, item.id, Vec::new());
                    continue;
                }
            };
            for point in points {
                for numeral in [point.x, point.y] {
                    self.coordinate(numeral, point.id);
                }
            }
        }
    }

    fn coordinate(&mut self, numeral: Numeral, id: Id) {
        if !self.is_coordinate(numeral) {
            let text = numeral_text(numeral, self.names());
            let message =
                format!("`{text}` is not a coordinate: a coordinate is an integer between -1000000 and 1000000, written in decimal (3.4, 11)");
            self.say(Code::Lc5005, message, id, Vec::new());
        }
    }

    /// The size of an element of the panel (11.5) or of a constant (11): two coordinates above zero.
    fn size(&mut self, size: Option<&Point>, what: &str, section: &str) {
        let Some(size) = size else { return };
        for numeral in [size.x, size.y] {
            if !self.is_coordinate(numeral) {
                self.coordinate(numeral, size.id);
            } else if let NumeralKind::Int(text) = numeral.kind
                && (numeral.negative || coordinate_value(self.names().resolve(text)) == Some(0))
            {
                let text = numeral_text(numeral, self.names());
                let message = format!("`{text}` is no size: the width and the height of {what} are above zero ({section})");
                self.say(Code::Lc5005, message, size.id, Vec::new());
            }
        }
    }

    /// `LC5025`: the wires left open from a value of the function (11). It does not wait for the other errors, as a hole does not:
    /// a name that nothing binds has its `LC5004`, which waits. Its wire has a value and a start, and no end.
    fn open_wires(&mut self, layout: &'a Layout, bound: &HashMap<Name, BoundBy>, sources: &HashMap<Name, String>) {
        for item in &layout.items {
            let LayoutKind::OpenWire { from, .. } = &item.kind else { continue };
            if bound.contains_key(from) {
                let shown = self.text(*from);
                let message = format!("the wire of `{shown}` is left open: it goes nowhere yet, so wire it to an input or remove it (11)");
                let mut diagnostic = self.diagnostic(Code::Lc5025, message, item.id);
                diagnostic.wires = vec![Source { value: Some(shown), from: sources.get(from).cloned(), to: None }];
                self.pass.push(self.scope.library, diagnostic);
            }
        }
    }

    /// The `element` entries (11.5): each names an element of the panel (`LC5004`), and an element has at most one (`LC5007`).
    fn elements(&mut self, layout: &'a Layout, panel: Option<&'a Panel>) {
        let elements: HashSet<Name> = panel.iter().flat_map(|panel| &panel.items).map(|item| item.name).collect();
        let mut first: HashMap<Name, Id> = HashMap::new();
        for item in &layout.items {
            let LayoutKind::Element { name, .. } = item.kind else { continue };
            if !elements.contains(&name) {
                let shown = self.text(name);
                let message = format!("`element {shown}` names nothing: the panel has no element `{shown}` (11.5)");
                self.say(Code::Lc5004, message, item.id, Vec::new());
            } else if let Some(first) = first.get(&name).copied() {
                let related = vec![self.here("the first entry for this element".to_owned(), first)];
                let message = "a second entry for the same element: an element has at most one entry (11.5)".to_owned();
                self.say(Code::Lc5007, message, item.id, related);
            } else {
                first.insert(name, item.id);
            }
        }
    }

    fn is_coordinate(&self, numeral: Numeral) -> bool {
        match numeral.kind {
            NumeralKind::Int(text) => coordinate_value(self.names().resolve(text)).is_some(),
            NumeralKind::Float(_) | NumeralKind::Inf | NumeralKind::Nan => false,
        }
    }

    /// An `extern` has no diagram, so its entries name nothing; an item kept for the containers has its `LC4006`.
    fn no_diagram(&mut self, layout: &'a Layout) {
        for item in layout.items.iter().filter(|item| !matches!(item.kind, LayoutKind::Container { .. })) {
            let message = "an `extern` function has no diagram, so this entry names nothing: `fmt` removes it (11)".to_owned();
            self.say(Code::Lc5004, message, item.id, Vec::new());
        }
    }

    /// `sized`: the nodes that can have a size; `bound`: how many bodies bind the name of each open wire; `notches` and `outputs`:
    /// what each entry of a notch, and of an output of a structure, names.
    fn layout(
        &mut self,
        layout: &'a Layout,
        wires: &Wires,
        signature: &Signature,
        (sized, bound): (&HashSet<Id>, &HashMap<Name, BoundBy>),
        (notches, outputs): (&HashMap<Id, Notch>, &HashMap<Id, Output>),
    ) {
        // The inputs and the outputs, once: a file can have an entry for each of a hundred thousand.
        let frame: (HashSet<Name>, HashSet<Name>) =
            (signature.params.iter().map(|param| param.name).collect(), signature.outputs.iter().map(|output| output.name).collect());
        let mut designated: HashMap<Designated, Id> = HashMap::with_capacity(layout.items.len());
        let mut work = work_on(layout, wires);
        // The wires at a place that an entry numbers, by the wire that they count as for an entry that does not (11).
        let mut numbered: HashMap<Counted, Id> = HashMap::new();
        // The entries that name the input of a value that enters a structure, by its wire, each with whether it writes the name that enters.
        let mut entering: HashMap<Designated, (&'a LayoutItem, bool)> = HashMap::new();
        for item in &layout.items {
            let (found, counted) = match &item.kind {
                LayoutKind::Frame { node: None, .. } => (Some(Designated::Frame(None)), None),
                LayoutKind::Frame { node: Some(node), .. } => (self.frame_entry(item, node, wires), None),
                LayoutKind::Terminal { output, name, .. } => (self.terminal_entry(item, *output, *name, &frame), None),
                LayoutKind::Notch { node, value, .. } => {
                    (notches.get(&item.id).and_then(|notch| self.notch_entry(item, *node, *value, *notch)), None)
                }
                LayoutKind::Output { node, output, .. } => {
                    (outputs.get(&item.id).and_then(|found| self.output_entry(item, *node, *output, *found)), None)
                }
                LayoutKind::Node { node, size, .. } => {
                    let found = self.node_entry(item, node, wires);
                    if let Some(Designated::Node(statement)) = found
                        && size.is_some()
                        && !sized.contains(&statement)
                    {
                        let shown = self.reference(*node);
                        let message = format!(
                            "the size of `node {shown}` names nothing: `{shown}` is no named constant that is a text or an array, and only those have a size (11)"
                        );
                        self.say(Code::Lc5004, message, item.id, Vec::new());
                    }
                    (found, None)
                }
                LayoutKind::OpenWire { from, at, .. } => (self.open_entry(item, *from, at, bound), None),
                LayoutKind::Wire { from, to, .. } => match self.wire_entry(item, from, to, wires, &mut work) {
                    Some((found, counted)) => (Some(found), counted),
                    None => (None, None),
                },
                // Judged by `elements` and `coordinates`, whatever the diagram holds.
                LayoutKind::Element { .. } | LayoutKind::Container { .. } => (None, None),
            };
            let Some(found) = found else { continue };
            // One value that reaches a node twice through inputs without a name is one wire for an entry that does not number its
            // place, and so is designated by an entry that numbers either (11).
            let first = designated.get(&found).copied().or_else(|| match found {
                Designated::Places(key) => numbered.get(&key).copied(),
                _ => counted.and_then(|key| designated.get(&Designated::Places(key)).copied()),
            });
            let own = wires.enters_by_its_name(item, found);
            if let (Some(own), Some((other, others_own))) = (own, entering.get(&found).copied())
                && own != others_own
            {
                // The name that enters has the wire: the entry of a name that enters no more, once nothing reads it there, is left without one.
                self.name_that_enters_no_more(if own { other } else { item });
                if own {
                    designated.insert(found, item.id);
                    entering.insert(found, (item, true));
                }
                continue;
            }
            if let Some(first) = first {
                let what = match found {
                    Designated::Frame(_) => "frame",
                    Designated::Terminal(..) => "terminal",
                    Designated::Notch(..) => "notch",
                    Designated::Output(..) => "output",
                    Designated::Node(_) => "node",
                    Designated::Wire(_) | Designated::Places(_) | Designated::Open(..) => "wire",
                };
                let related = vec![self.here(format!("the first entry for this {what}"), first)];
                let message = match found {
                    Designated::Open(..) => "a second open wire of the same value with the same end (11)".to_owned(),
                    _ => format!("a second entry for the same {what}: a {what} has at most one entry (11)"),
                };
                self.say(Code::Lc5007, message, item.id, related);
            } else {
                designated.insert(found, item.id);
                if let Some(own) = own {
                    entering.insert(found, (item, own));
                }
                if matches!(notches.get(&item.id), Some(Notch::Found(PlacedNotch { read: false, .. }))) {
                    self.unread_notch(item);
                }
                if let Some(key) = counted {
                    numbered.entry(key).or_insert(item.id);
                }
            }
        }
    }

    /// `LC5006`: an entry whose input is a name of the value that does not enter the structure, beside the entry of the name that does.
    fn name_that_enters_no_more(&mut self, item: &LayoutItem) {
        let LayoutKind::Wire { from, to, .. } = &item.kind else { return };
        let (start, end) = (self.reference(from.node), self.reference(to.node));
        let input = to.terminal.map(|input| self.entry_text(input)).unwrap_or_default();
        let message = format!(
            "`wire {start} -> {end}.{input}` names no wire: nothing reads `{input}` in `{end}`, where its value enters by another name, which has an entry (11)"
        );
        self.refuse_wire_entry(Code::Lc5006, message, item);
    }

    /// The `wire` entries of a function with an error: only what several wires match is kept for the drawing, and nothing is said.
    fn ambiguous_wires(&mut self, layout: &'a Layout, wires: &Wires) {
        let mut work = work_on(layout, wires);
        for item in &layout.items {
            if let LayoutKind::Wire { from, to, .. } = &item.kind {
                self.wire_entry(item, from, to, wires, &mut work);
            }
        }
    }

    fn reference(&self, node: NodeRef) -> String {
        let name = self.text(node.name);
        if node.is_label { format!("#{name}") } else { name }
    }

    /// What follows the `.` of a reference: `b`, `1`, `errs.1`.
    fn entry_text(&self, terminal: Entry) -> String {
        cut_text(&terminal.text(self.names())).into_owned()
    }

    /// What a name that designates no node is, for the message.
    fn frame_terminal(node: NodeRef, wires: &Wires) -> Option<&'static str> {
        if node.is_label {
            return None;
        }
        wires.frame.get(&node.name).copied()
    }

    fn node_entry(&mut self, item: &'a LayoutItem, node: &NodeRef, wires: &Wires) -> Option<Designated> {
        let shown = self.reference(*node);
        match wires.nodes.get(&(node.name, node.is_label)).map(Vec::as_slice) {
            Some([only]) => Some(Designated::Node(*only)),
            Some([_, _, ..]) => {
                let message = format!("`node {shown}` is ambiguous: `{shown}` names a node in several bodies, and a label tells them apart (11)");
                self.say(Code::Lc5006, message, item.id, Vec::new());
                None
            }
            _ => {
                let message = match Self::frame_terminal(*node, wires) {
                    Some(what) => {
                        format!("`node {shown}` names nothing: `{shown}` is {what} of the function, a terminal of its frame, not a node (11)")
                    }
                    None => format!("`node {shown}` names no node: a node is designated by its label, or by the name of its line (11)"),
                };
                self.say(Code::Lc5004, message, item.id, Vec::new());
                None
            }
        }
    }

    /// `input x at y` or `output x at y`: a terminal of the frame of the function, of that kind (11).
    fn terminal_entry(
        &mut self,
        item: &'a LayoutItem,
        output: bool,
        name: Name,
        (inputs, outputs): &(HashSet<Name>, HashSet<Name>),
    ) -> Option<Designated> {
        let found = if output { outputs.contains(&name) } else { inputs.contains(&name) };
        if found {
            return Some(Designated::Terminal(output, name));
        }
        let shown = self.text(name);
        let (kind, other, one) = if output { ("output", "an input", "an output") } else { ("input", "an output", "an input") };
        let other_kind = if output { inputs.contains(&name) } else { outputs.contains(&name) };
        let message = match other_kind {
            true => format!("`{kind} {shown} at` names no {kind}: `{shown}` is {other} of the function, not {one} (11)"),
            false => format!("`{kind} {shown} at` names no {kind}: the function has no {kind} `{shown}` (11)"),
        };
        self.say(Code::Lc5004, message, item.id, Vec::new());
        None
    }

    /// `LC5026`: a notch that its entry makes, since nothing reads its value inside the structure (11). The program runs.
    fn unread_notch(&mut self, item: &'a LayoutItem) {
        let LayoutKind::Notch { node, value, .. } = &item.kind else { return };
        let (structure, entering) = (self.reference(*node), self.text(*value));
        let message = format!("`{entering}` enters `{structure}`, and nothing reads it there: read it inside, or remove its entry of `layout` (11)");
        let mut diagnostic = self.diagnostic(Code::Lc5026, message, item.id);
        diagnostic.wires = vec![Source { to: Some(format!("{structure}.{entering}")), value: Some(entering), from: None }];
        self.pass.push(self.scope.library, diagnostic);
    }

    /// `input total.k at y`: the notch of a value on the edge of a structure (11).
    fn notch_entry(&mut self, item: &'a LayoutItem, node: NodeRef, value: Name, notch: Notch) -> Option<Designated> {
        let (structure, entering) = (self.reference(node), self.text(value));
        let entry = format!("input {structure}.{entering} at");
        let (code, message) = match notch {
            Notch::Found(notch) => return Some(Designated::Notch(notch.structure, notch.value)),
            Notch::NoNode => (
                Code::Lc5004,
                format!("`{entry}` names no notch: `{structure}` names no structure, which its label or the name of its line designates (11)"),
            ),
            Notch::NoStructure => {
                (Code::Lc5004, format!("`{entry}` names no notch: `{structure}` is a node, not a structure, and only a structure has notches (11)"))
            }
            Notch::Several => {
                (Code::Lc5006, format!("`{entry}` is ambiguous: `{structure}` names a node in several bodies, and a label tells them apart (11)"))
            }
            Notch::NoValue => (Code::Lc5004, format!("`{entry}` names no notch: `{entering}` is no value of this function (11)")),
            Notch::NotSeen => {
                (Code::Lc5006, format!("`{entry}` names no notch: `{entering}` cannot be seen from the frame around `{structure}` (11)"))
            }
            Notch::Hidden { by_a_clause: true } => (
                Code::Lc5006,
                format!("`{entry}` names no notch: `{entering}` is a carry or an `in` clause of `{structure}`, whose height is not set (11)"),
            ),
            Notch::Hidden { by_a_clause: false } => {
                (Code::Lc5006, format!("`{entry}` names no notch: `{structure}` binds `{entering}` inside, which hides the value outside (11, R-3)"))
            }
            Notch::Cycle => {
                (Code::Lc5006, format!("`{entry}` names no notch: `{entering}` depends on what `{structure}` gives, so it cannot enter it (11, 5.2)"))
            }
        };
        self.say(code, message, item.id, Vec::new());
        None
    }

    /// `output scaled.latest at y`: an output on the edge of its structure (11).
    fn output_entry(&mut self, item: &'a LayoutItem, node: NodeRef, output: Name, found: Output) -> Option<Designated> {
        let (structure, given) = (self.reference(node), self.text(output));
        let entry = format!("output {structure}.{given} at");
        let (code, message) = match found {
            Output::Found(found) => return Some(Designated::Output(found.structure, found.place)),
            Output::NoNode => (
                Code::Lc5004,
                format!("`{entry}` names no output: `{structure}` names no structure, which its label or the name of its line designates (11)"),
            ),
            Output::NoStructure => (
                Code::Lc5004,
                format!("`{entry}` names no output: `{structure}` is a node, not a structure, and only a structure has these heights (11)"),
            ),
            Output::Several => {
                (Code::Lc5006, format!("`{entry}` is ambiguous: `{structure}` names a node in several bodies, and a label tells them apart (11)"))
            }
            Output::NotGiven => (Code::Lc5004, format!("`{entry}` names no output: the line of `{structure}` gives no output `{given}` (11)")),
            Output::Carry => (Code::Lc5006, format!("`{entry}` places nothing: `{given}` is a carry of `{structure}`, whose height is not set (11)")),
            Output::BottomError => (
                Code::Lc5006,
                format!("`{entry}` places nothing: `{given}` is the error of `{structure}`, which stays on the bottom line of its frame (11)"),
            ),
        };
        self.say(code, message, item.id, Vec::new());
        None
    }

    /// `frame ys size (w, h)`: the size of a structure, which its label or the name of its line designates, as a node.
    fn frame_entry(&mut self, item: &'a LayoutItem, node: &NodeRef, wires: &Wires) -> Option<Designated> {
        let shown = self.reference(*node);
        match wires.nodes.get(&(node.name, node.is_label)).map(Vec::as_slice) {
            Some([only]) if wires.structures.contains(only) => Some(Designated::Frame(Some(*only))),
            Some([_]) => {
                let message =
                    format!("`frame {shown} size` names nothing: `{shown}` is a node, not a structure, and only a structure has a frame (11)");
                self.say(Code::Lc5004, message, item.id, Vec::new());
                None
            }
            Some([_, _, ..]) => {
                let message =
                    format!("`frame {shown} size` is ambiguous: `{shown}` names a node in several bodies, and a label tells them apart (11)");
                self.say(Code::Lc5006, message, item.id, Vec::new());
                None
            }
            _ => {
                let message =
                    format!("`frame {shown} size` names no structure: a structure is designated by its label, or by the name of its line (11)");
                self.say(Code::Lc5004, message, item.id, Vec::new());
                None
            }
        }
    }

    /// `wire value -> ? … at (x, y)`: the open wire of a value that one body binds, by its end (11).
    fn open_entry(&mut self, item: &'a LayoutItem, from: Name, at: &Point, bound: &HashMap<Name, BoundBy>) -> Option<Designated> {
        let shown = self.text(from);
        match bound.get(&from).map(|bound| bound.bodies) {
            None => {
                let message = format!("`wire {shown} -> ?` names no wire: `{shown}` is no value of this function (11)");
                self.say(Code::Lc5004, message, item.id, Vec::new());
                return None;
            }
            Some(1) => {}
            Some(_) => {
                let message = format!("`wire {shown} -> ?` is ambiguous: `{shown}` is bound in several bodies, so the wire has no frame (11)");
                self.say(Code::Lc5006, message, item.id, Vec::new());
            }
        }
        Some(Designated::Open(from, signed_coordinate(at.x, self.names())?, signed_coordinate(at.y, self.names())?))
    }

    /// A `wire` entry that names no wire: said, and kept for the drawing. An error of the function can hide the wire.
    fn refuse_wire_entry(&mut self, code: Code, message: String, item: &LayoutItem) {
        if self.clean {
            self.say(code, message, item.id, Vec::new());
            self.resolved.refuse_wire(item.id);
        }
    }

    /// What a `wire` entry designates, and the wire that a wire at a place counts as for an entry that does not number it. `Namesakes` of
    /// `labcraft-edit` reads an entry the same way, to find the node whose label it follows: a change here has to be made there too.
    fn wire_entry(
        &mut self,
        item: &'a LayoutItem,
        from: &TerminalRef,
        to: &TerminalRef,
        wires: &Wires,
        work: &mut u64,
    ) -> Option<(Designated, Option<Counted>)> {
        let (start, end) = (self.reference(from.node), self.reference(to.node));
        if let Some(terminal) = from.terminal {
            let terminal = self.entry_text(terminal);
            let message =
                format!("`wire {start}.{terminal} -> …` names no wire: a wire starts at the name of the value it carries, without a terminal (11)");
            self.refuse_wire_entry(Code::Lc5004, message, item);
            return None;
        }
        let Some(starts) = wires.starts.get(&(from.node.name, from.node.is_label)) else {
            let message = format!("`wire {start} -> {end}` names no wire: `{start}` is no value and no label of this function (11)");
            self.refuse_wire_entry(Code::Lc5004, message, item);
            return None;
        };
        let Some(ends) = wires.ends.get(&(to.node.name, to.node.is_label)) else {
            let message = match Self::frame_terminal(to.node, wires) {
                Some(what) => format!("`wire {start} -> {end}` names no wire: `{end}` is {what} of the function, where no wire ends (11)"),
                None => format!("`wire {start} -> {end}` names no wire: `{end}` names no node and no output of this function (11)"),
            };
            self.refuse_wire_entry(Code::Lc5004, message, item);
            return None;
        };
        if wires.overflow {
            return None;
        }
        let named = to.terminal.and_then(Entry::name);
        // `after` is the order input of every call (R-15); a carry, a field or a value can bear that name too.
        let after = named.is_some_and(|input| self.names().resolve(input) == "after");
        // An input can be the name by which a value from outside enters, or, when that name enters by no wire, another name of the value.
        let crossing = named.and_then(|input| wires.starts.get(&(input, false)));
        let (mut matched, mut unnamed, mut by_another_name) = (Matched::default(), Matched::default(), Matched::default());
        for start in starts.as_slice() {
            for end in ends {
                // Each list is read once, against a budget: a name defined in many bodies, or a value that reaches one node through many
                // inputs, would make each entry long. Beyond the budget nothing more is said, as in pass 5.
                let list = wires.between.get(&(*start, *end)).map_or(&[][..], Few::as_slice);
                let cost = u64::try_from(list.len()).unwrap_or(u64::MAX).saturating_add(1);
                if cost > *work {
                    *work = 0;
                    self.pass.cut_short |= self.clean;
                    return None;
                }
                *work -= cost;
                for index in list {
                    let Some(wire) = wires.list.get(*index as usize) else { continue };
                    let key = (wire.start, wire.end, wire.frame, wire.input.unplaced());
                    let fits = match (to.terminal, wire.input) {
                        (None, _) => true,
                        (Some(Entry::Name(input)), Input::Named(name) | Input::Value(name, _)) => name == input,
                        (Some(Entry::Name(_)), Input::After) => after,
                        (Some(Entry::Name(input)), Input::Crossing(value)) => {
                            let own = wires.names.get(&value) == Some(&input);
                            if !own && crossing.is_some_and(|names| names.contains(&wire.start)) {
                                by_another_name.push(key, *index);
                            }
                            own
                        }
                        (Some(Entry::Place(wanted)), Input::Place(place)) => place == wanted,
                        (Some(Entry::Value { param, place: wanted }), Input::Value(name, place)) => name == param && place == wanted,
                        (Some(_), _) => false,
                    };
                    if fits {
                        matched.push(key, *index);
                        if matches!(wire.input, Input::Unnamed | Input::Place(_)) {
                            unnamed.push(key, *index);
                        }
                    }
                }
            }
        }
        let Some(input) = to.terminal else {
            // Of several, the one that reaches an input without a name: the selector, a value of a variant, an element of an array, and
            // inside `until`, `collect`, `yield` (spec 11).
            if matched.count > 1 && unnamed.count == 1 {
                return self.one_of(item, &unnamed, &start, (&end, ""), wires);
            }
            return self.one_of(item, &matched, &start, (&end, ""), wires);
        };
        if matched.count == 0 {
            matched = by_another_name;
        }
        if matched.count == 0 && !ends.iter().any(|candidate| wires.has_input(*candidate, input, after)) {
            let input = self.entry_text(input);
            let message = match to.terminal {
                Some(Entry::Name(_)) | None => format!("`wire {start} -> {end}.{input}` names no wire: `{end}` has no input `{input}` (11)"),
                Some(_) => format!("`wire {start} -> {end}.{input}` names no wire: `{end}` has no input at that place, which counts from 0 (11)"),
            };
            self.refuse_wire_entry(Code::Lc5004, message, item);
            return None;
        }
        let input = format!(".{}", self.entry_text(input));
        self.one_of(item, &matched, &start, (&end, &input), wires)
    }

    /// The one wire that an entry matches, or the wires that count as one. `written`: the input that the entry names, with its dot.
    fn one_of(
        &mut self,
        item: &'a LayoutItem,
        matched: &Matched,
        start: &str,
        (end, written): (&str, &str),
        wires: &Wires,
    ) -> Option<(Designated, Option<Counted>)> {
        match (matched.count, matched.sample.as_slice()) {
            (1, [only]) => {
                if let Some(Wire { input: Input::Crossing(value), end: End::Node(structure), .. }) = wires.list.get(only.first as usize) {
                    self.resolved.set_crossing(item.id, *structure, *value);
                }
                let counted = only.key.filter(|key| matches!(key.3, Input::Place(_) | Input::Value(..)));
                match (only.more, counted) {
                    (true, Some(key)) => Some((Designated::Places(key), None)),
                    _ => Some((Designated::Wire(only.first as usize), counted)),
                }
            }
            (0, _) => {
                let message = format!("`wire {start} -> {end}{written}` names no wire: `{start}` does not go to `{end}{written}` (11)");
                self.refuse_wire_entry(Code::Lc5006, message, item);
                None
            }
            (count, sample) => {
                let mut inputs: Vec<String> = sample
                    .iter()
                    .filter_map(|group| wires.list.get(group.first as usize))
                    .filter_map(|wire| wires.input_text(wire.input, self.names()))
                    .map(|input| format!("`{end}.{}`", cut_text(&input)))
                    .collect();
                inputs.sort();
                inputs.dedup();
                // Only when the names tell every wire apart: otherwise naming the input would not settle it.
                let hint = if inputs.len() == count { format!(": name the input, {}", inputs.join(" or ")) } else { String::new() };
                if self.clean {
                    let message = format!("`wire {start} -> {end}{written}` is ambiguous: {count} wires join them{hint} (11)");
                    self.say(Code::Lc5006, message, item.id, Vec::new());
                }
                self.resolved.refuse_wire(item.id);
                None
            }
        }
    }
}

/// The work allowed on matching the entries of `layout` to `wires`.
fn work_on(layout: &Layout, wires: &Wires) -> u64 {
    let items = u64::try_from(layout.items.len().saturating_add(wires.list.len())).unwrap_or(u64::MAX);
    items.saturating_mul(WORK_PER_ITEM).max(MIN_WORK)
}

/// A wire as an entry that does not number a place counts it: one value that reaches a node twice through inputs without a name is
/// one wire (11).
type Counted = (Start, End, u32, Input);

/// The wires that an entry matches: how many, and the first few, which is all that a message needs; each with the wires that count
/// as the same one.
#[derive(Default)]
struct Matched {
    count: usize,
    sample: Vec<Group>,
    /// The wire counted last, and whether it is in `sample`.
    last: Option<(Counted, bool)>,
}

/// The wires that count as one: the first, its key, and whether there are more.
#[derive(Clone, Copy)]
struct Group {
    first: u32,
    key: Option<Counted>,
    more: bool,
}

impl Matched {
    const SAMPLE: usize = 5;

    /// The list of wires holds each once: only a place makes two of them count as one, and the wires of one value to the places of one
    /// node come one after the other, as the node reads them, so a comparison with the last one is enough: a million elements cost no
    /// hash each.
    fn push(&mut self, key: Counted, index: u32) {
        let placed = matches!(key.3, Input::Place(_) | Input::Value(..));
        if let Some((last, sampled)) = self.last
            && placed
            && last == key
        {
            if let (true, Some(group)) = (sampled, self.sample.last_mut()) {
                group.more = true;
            }
            return;
        }
        self.count = self.count.saturating_add(1);
        let sampled = self.sample.len() < Self::SAMPLE;
        if sampled {
            self.sample.push(Group { first: index, key: Some(key), more: false });
        }
        self.last = Some((key, sampled));
    }
}

/// The text of a number as written, for a message.
fn numeral_text(numeral: Numeral, names: &Interner) -> String {
    let digits = match numeral.kind {
        NumeralKind::Int(text) | NumeralKind::Float(text) => cut_text(names.resolve(text)).into_owned(),
        NumeralKind::Inf => "inf".to_owned(),
        NumeralKind::Nan => "nan".to_owned(),
    };
    if numeral.negative { format!("-{digits}") } else { digits }
}

/// What a layout entry designates, for `LC5007`.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Designated {
    /// The frame of the function, or of a structure.
    Frame(Option<Id>),
    /// A terminal of the frame of the function: an output or an input, by its name.
    Terminal(bool, Name),
    /// The notch of a value on the edge of a structure: its statement, and what defines the value.
    Notch(Id, Id),
    /// An output of a structure: its statement, and its place among what the line gives.
    Output(Id, usize),
    Node(Id),
    Wire(usize),
    /// The wires of one value to the places of one node, which an entry that does not number its place counts as one (11).
    Places(Counted),
    /// An open wire, by its value and its end (11).
    Open(Name, i64, i64),
}

/// What binds the name of an open wire.
#[derive(Clone, Copy)]
pub(super) struct BoundBy {
    /// How many bodies bind it.
    pub bodies: usize,
    /// The first value of that name, in the order of the bodies.
    pub value: Id,
}

/// What binds the name of each open wire of `layout`, for the names that one body binds at least (11): an input, a target of a
/// line, an `in`, a carry, a name of a pattern. An element parameter is no value (10.1).
pub(super) fn bound_by(layout: &Layout, function: &Function) -> HashMap<Name, BoundBy> {
    let wanted: HashSet<Name> = layout
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            LayoutKind::OpenWire { from, .. } => Some(*from),
            _ => None,
        })
        .collect();
    let mut bound = HashMap::new();
    if wanted.is_empty() {
        return bound;
    }
    let inputs = function.signature.params.iter().filter(|param| !param.element).map(|param| (param.name, param.id)).collect();
    count_body(&function.body, inputs, &wanted, &mut bound);
    bound
}

/// `head`: the names that the body binds before its lines.
fn count_body(body: &Body, head: Vec<(Name, Id)>, wanted: &HashSet<Name>, bound: &mut HashMap<Name, BoundBy>) {
    let lines = body.statements.iter().flat_map(targets).filter_map(|target| match target {
        Line::Name(id, name) => Some((*name, *id)),
        Line::Next(..) | Line::Skip(_) => None,
    });
    // Once for each body: an input and an output of one name are both of the body of the function (R-2).
    let mut here = HashSet::new();
    for (name, value) in head.into_iter().chain(lines).filter(|(name, _)| wanted.contains(name)) {
        if here.insert(name) {
            bound.entry(name).or_insert(BoundBy { bodies: 0, value }).bodies += 1;
        }
    }
    for statement in &body.statements {
        let StatementKind::Binding { value, .. } = &statement.kind else { continue };
        match value {
            Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
                for arm in value.arms() {
                    count_body(&arm.body, arm_names(arm), wanted, bound);
                }
            }
            Rhs::For(structure) => count_body(&structure.body, clause_names(&structure.clauses), wanted, bound),
            Rhs::Loop(structure) => count_body(&structure.body, clause_names(&structure.clauses), wanted, bound),
            Rhs::Call(_) | Rhs::Struct(_) | Rhs::Operand(_) => {}
        }
    }
}

/// What the clauses of a loop bind in its body.
fn clause_names(clauses: &[Clause]) -> Vec<(Name, Id)> {
    let name = |clause: &Clause| match &clause.kind {
        ClauseKind::In(clause) => (clause.name, clause.id),
        ClauseKind::Carry(carry) => (carry.name, carry.id),
    };
    clauses.iter().map(name).collect()
}

/// What the patterns of an arm bind in its body.
fn arm_names(arm: &labcraft_graph::Arm) -> Vec<(Name, Id)> {
    arm.patterns().flat_map(|pattern| pattern.bindings().iter().map(|binding| (binding.name, binding.id))).collect()
}

/// The nodes that can have a size, when an entry gives one: the named constants that are a text or an array of constants (11, 5.1), by
/// the id of their line.
fn sized_nodes(layout: &Layout, function: &Function, resolved: &Resolved) -> HashSet<Id> {
    if !layout.items.iter().any(|item| matches!(item.kind, LayoutKind::Node { size: Some(_), .. })) {
        return HashSet::new();
    }
    let mut lines = HashMap::new();
    let mut statements = Vec::new();
    let mut pending = vec![&function.body];
    while let Some(body) = pending.pop() {
        for statement in &body.statements {
            let StatementKind::Binding { targets, value } = &statement.kind else { continue };
            match value {
                Rhs::Operand(operand) => {
                    if let [Line::Name(id, _)] = targets.as_ref() {
                        lines.insert(*id, operand);
                        statements.push((statement.id, operand));
                    }
                }
                Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => pending.extend(value.arms().iter().map(|arm| &arm.body)),
                Rhs::For(structure) => pending.push(&structure.body),
                Rhs::Loop(structure) => pending.push(&structure.body),
                Rhs::Call(_) | Rhs::Struct(_) => {}
            }
        }
    }
    let mut known = HashMap::new();
    statements
        .into_iter()
        .filter(|(_, operand)| match operand {
            Operand::Text(..) => true,
            Operand::Array(..) | Operand::Bracket(..) => !holds_wire(std::slice::from_ref(*operand), &lines, resolved, &mut known),
            _ => false,
        })
        .map(|(statement, _)| statement)
        .collect()
}

/// Where a wire starts: a value, through the names that a line `x = y` gives it, or the label that an `after:` names.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Start {
    Value(Id),
    Label(Id),
}

/// Where a wire ends.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum End {
    /// A node, by the id of its statement.
    Node(Id),
    /// A structure, seen from inside: `next`, `until`, `collect`, `yield`.
    Inside(Id),
    /// An output of the function.
    Output(Name),
}

/// The input of a node that a wire reaches.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Input {
    Named(Name),
    /// A value of a variadic parameter, by its place in it, from 0 (11).
    Value(Name, u32),
    /// An input without a name that is numbered (11): an element of an array, a value of a variant, the selector of a `match`.
    Place(u32),
    After,
    /// Where a value from outside crosses the edge of a structure, by what defines the name read inside: a second name, `x = y`, crosses it
    /// by a wire of its own (11).
    Crossing(Id),
    /// What goes to `until`, `collect` or `yield`, or to an output.
    Unnamed,
}

impl Input {
    /// The input without its place, as an entry that does not number one counts it.
    fn unplaced(self) -> Input {
        match self {
            Input::Value(name, _) => Input::Value(name, u32::MAX),
            Input::Place(_) => Input::Place(u32::MAX),
            other => other,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Wire {
    start: Start,
    end: End,
    input: Input,
    /// The frame where it is drawn: two arms that yield one value draw two wires.
    frame: u32,
}

/// A body: the function, a loop or an arm.
#[derive(Clone, Copy)]
struct Frame {
    parent: u32,
    /// The statement of its structure; `None` for the function.
    structure: Option<Id>,
}

/// The parameters of what a call reaches, by its callee.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Callee {
    Function(u32, Name),
    Primitive(PrimitiveLibrary, Name),
}

/// The parameters of a callee, in order and as a set, and the place of its variadic parameter.
type Params = (Rc<[Name]>, Rc<HashSet<Name>>, Option<u32>);

/// The wires of a function as the diagram draws them, and what a layout entry can name.
/// A set that most often holds one thing, which then costs no allocation of its own: a function can have a million names.
enum Few<T> {
    One(T),
    /// In order, and as a set: boxed, so that One stays small.
    Many(Box<(Vec<T>, HashSet<T>)>),
}

impl<T: Copy + Eq + std::hash::Hash> Few<T> {
    fn insert(&mut self, value: T) {
        match self {
            Few::One(first) if *first == value => {}
            Few::One(first) => {
                let first = *first;
                *self = Few::Many(Box::new((vec![first, value], HashSet::from([first, value]))));
            }
            Few::Many(many) => {
                if many.1.insert(value) {
                    many.0.push(value);
                }
            }
        }
    }

    fn as_slice(&self) -> &[T] {
        match self {
            Few::One(only) => std::slice::from_ref(only),
            Few::Many(many) => &many.0,
        }
    }

    fn contains(&self, value: &T) -> bool {
        match self {
            Few::One(only) => only == value,
            Few::Many(many) => many.1.contains(value),
        }
    }
}

/// Wire indices by key, most keys having one wire.
fn add_index<K: Eq + std::hash::Hash>(map: &mut HashMap<K, Few<u32>>, key: K, index: u32) {
    match map.get_mut(&key) {
        Some(few) => few.insert(index),
        None => {
            map.insert(key, Few::One(index));
        }
    }
}

struct Wires {
    /// Only the wires of the values that the entries name, as a start or as an input: the others would cost the size of the function
    /// times its depth, and say nothing.
    list: Vec<Wire>,
    /// By where they start and where they end.
    between: HashMap<(Start, End), Few<u32>>,
    /// Where a value from outside crosses into a structure, by that value, whichever of its names is read inside.
    crossings: HashSet<(Id, End)>,
    /// More wires than the limit: a file built for it, of which nothing more is said.
    overflow: bool,
    /// What a wire can start at, by name and whether it is a label.
    starts: HashMap<(Name, bool), Few<Start>>,
    /// The calls, which all have the order input `after`.
    calls: HashSet<End>,
    /// The inputs and outputs of the function, which are terminals of its frame, not nodes.
    frame: HashMap<Name, &'static str>,
    /// What a wire can end at, and what a `node` entry names.
    ends: HashMap<(Name, bool), Vec<End>>,
    nodes: HashMap<(Name, bool), Vec<Id>>,
    /// The nodes that are structures, which have a frame of their own.
    structures: HashSet<Id>,
    /// The inputs that a node has: those its wires reach, the parameters of a call, the fields of a construction, the clauses of a loop.
    inputs: HashMap<End, HashSet<Input>>,
    /// The parameters of a call, shared by the calls of one function: a function can have a million of them.
    params: HashMap<End, Rc<HashSet<Name>>>,
    /// How many places a node numbers (11): its inputs without a name (`None`), the values of its variadic parameter. A count,
    /// not a set: an array can have a million elements.
    places: Places,
    /// The name of each value, by which it crosses an edge.
    names: HashMap<Id, Name>,
}

/// How many places a node numbers, by the node and the variadic parameter (`None` for its inputs without a name).
type Places = HashMap<(End, Option<Name>), u32>;

impl Wires {
    /// Whether a node has an input that an entry names `input`, even one that no wire reaches.
    fn has_input(&self, end: End, input: Entry, after: bool) -> bool {
        let inputs = self.inputs.get(&end);
        let has = |candidate: Input| inputs.is_some_and(|inputs| inputs.contains(&candidate));
        let numbers = |param: Option<Name>, place: u32| self.places.get(&(end, param)).is_some_and(|count| place < *count);
        let input = match input {
            Entry::Name(name) => name,
            Entry::Place(place) => return numbers(None, place),
            Entry::Value { param, place } => return numbers(Some(param), place),
        };
        (after && self.calls.contains(&end))
            || has(Input::Named(input))
            || self.params.get(&end).is_some_and(|params| params.contains(&input))
            || self.starts.get(&(input, false)).is_some_and(|starts| {
                starts.as_slice().iter().any(|start| matches!(start, Start::Value(value) if self.crossings.contains(&(*value, end))))
            })
    }

    /// Whether the entry `item`, which designates `found`, a wire that enters a structure, writes the name that enters as its input, and not
    /// another name of the value; none for another wire, and for an entry that names no input.
    fn enters_by_its_name(&self, item: &LayoutItem, found: Designated) -> Option<bool> {
        let (Designated::Wire(index), LayoutKind::Wire { to, .. }) = (found, &item.kind) else { return None };
        match (self.list.get(index)?.input, to.terminal?) {
            (Input::Crossing(value), Entry::Name(input)) => Some(self.names.get(&value) == Some(&input)),
            _ => None,
        }
    }

    fn input_text(&self, input: Input, names: &Interner) -> Option<String> {
        match input {
            Input::Named(name) => Some(names.resolve(name).to_owned()),
            Input::Value(name, place) => Some(format!("{}.{place}", names.resolve(name))),
            Input::Place(place) => Some(place.to_string()),
            Input::After => Some("after".to_owned()),
            Input::Crossing(value) => self.names.get(&value).map(|name| names.resolve(*name).to_owned()),
            Input::Unnamed => None,
        }
    }
}

/// A start once every line `x = y` is known.
fn lift(aliases: &HashMap<Id, Id>, roots: &mut HashMap<Id, Id>, start: Start) -> Start {
    match start {
        Start::Value(id) => Start::Value(root_of(aliases, roots, id)),
        Start::Label(_) => start,
    }
}

/// What a line `x = y` gives a second name, through a chain of them, each link once: a chain is as long as the file.
fn root_of(aliases: &HashMap<Id, Id>, roots: &mut HashMap<Id, Id>, id: Id) -> Id {
    let mut chain = Vec::new();
    let mut current = id;
    let root = loop {
        if let Some(known) = roots.get(&current) {
            break *known;
        }
        match aliases.get(&current) {
            // A cycle has its `LC4001`, and this pass waits for it to be fixed: the bound only guards a mistake.
            Some(next) if chain.len() <= aliases.len() => {
                chain.push(current);
                current = *next;
            }
            _ => break current,
        }
    };
    for member in chain {
        roots.insert(member, root);
    }
    root
}

/// What builds [`Wires`]: one walk of the function.
struct Builder<'r, 'w, 'a> {
    resolved: &'r Resolved,
    context: &'r Context<'w, 'a>,
    frames: Vec<Frame>,
    /// By the id of what defines it: a value, a label.
    defined: HashMap<Id, (Name, u32)>,
    /// The labels among defined.
    labels: HashSet<Id>,
    aliases: HashMap<Id, Id>,
    list: Vec<Wire>,
    /// A value whose wire already leaves this frame for the one around it, and so goes on to where it is defined.
    crossed: HashSet<(Start, u32)>,
    nodes: HashMap<(Name, bool), Vec<Id>>,
    /// The structures, and the frame that holds each.
    structures: HashMap<Id, u32>,
    inputs: HashMap<End, HashSet<Input>>,
    params: HashMap<End, Rc<HashSet<Name>>>,
    places: Places,
    calls: HashSet<End>,
    callees: HashMap<Callee, Params>,
    /// What the wires of which are made, by the id of what defines it; `None` on the first walk, which makes none.
    wanted: Option<HashSet<Id>>,
    limit: usize,
    overflow: bool,
}

impl Wires {
    /// `mentioned`: the names that the `wire` entries give, as a start or as an input. `limit`: the most wires that it makes.
    fn of<'a>(
        function: &'a Function,
        signature: &'a Signature,
        resolved: &Resolved,
        context: &Context<'_, 'a>,
        mentioned: &HashSet<(Name, bool)>,
        limit: usize,
    ) -> Self {
        // A first walk for the names and the lines `x = y`, which may come after what reads them (5.2), then one for the wires.
        let wanted = {
            let mut first = Builder::new(resolved, context, signature, None, 0);
            first.body(&function.body, 0);
            first.wanted(mentioned)
        };
        let mut builder = Builder::new(resolved, context, signature, Some(wanted), limit);
        builder.body(&function.body, 0);
        // In one order whatever the map gives, so that a file always gives the same report.
        let mut placed: Vec<PlacedNotch> = resolved.notches().collect();
        placed.sort_unstable_by_key(|notch| (notch.structure, notch.value));
        for notch in placed {
            builder.enter_structure(notch.value, notch.structure);
        }
        builder.finish(signature)
    }
}

impl<'r, 'w, 'a> Builder<'r, 'w, 'a> {
    fn new(resolved: &'r Resolved, context: &'r Context<'w, 'a>, signature: &Signature, wanted: Option<HashSet<Id>>, limit: usize) -> Self {
        let mut defined = HashMap::with_capacity(signature.params.len() + signature.outputs.len());
        for param in &signature.params {
            defined.insert(param.id, (param.name, 0));
        }
        for output in &signature.outputs {
            defined.insert(output.id, (output.name, 0));
        }
        Builder {
            resolved,
            context,
            frames: vec![Frame { parent: NONE, structure: None }],
            defined,
            labels: HashSet::new(),
            aliases: HashMap::new(),
            list: Vec::new(),
            crossed: HashSet::new(),
            nodes: HashMap::new(),
            structures: HashMap::new(),
            inputs: HashMap::new(),
            params: HashMap::new(),
            places: HashMap::new(),
            calls: HashSet::new(),
            callees: HashMap::new(),
            wanted,
            limit,
            overflow: false,
        }
    }

    /// Every value and label that bears a name in `mentioned`, through the lines `x = y` that give one wire several names.
    fn wanted(&self, mentioned: &HashSet<(Name, bool)>) -> HashSet<Id> {
        let mut roots = HashMap::with_capacity(self.aliases.len());
        let mut root = |id: Id| if self.labels.contains(&id) { id } else { root_of(&self.aliases, &mut roots, id) };
        let mut wanted_roots = HashSet::new();
        for (id, (name, _)) in &self.defined {
            if mentioned.contains(&(*name, self.labels.contains(id))) {
                wanted_roots.insert(root(*id));
            }
        }
        let mut wanted = HashSet::new();
        for id in self.defined.keys() {
            if wanted_roots.contains(&root(*id)) {
                wanted.insert(*id);
            }
        }
        wanted
    }
}

impl<'a> Builder<'_, '_, 'a> {
    /// Once every line `x = y` is known, since the order of lines has no meaning (5.2): a wire read as `x` is the wire of `y`.
    fn finish(self, signature: &'a Signature) -> Wires {
        let Builder { defined, labels, aliases, list: read, nodes, structures, inputs, params, places, calls, overflow, .. } = self;
        let mut roots = HashMap::with_capacity(aliases.len());
        let mut starts: HashMap<(Name, bool), Few<Start>> = HashMap::with_capacity(defined.len());
        for (id, (name, _)) in &defined {
            // A label is defined by its own id, which `after:` names.
            let is_label = labels.contains(id);
            let start = if is_label { Start::Label(*id) } else { lift(&aliases, &mut roots, Start::Value(*id)) };
            match starts.get_mut(&(*name, is_label)) {
                Some(few) => few.insert(start),
                None => {
                    starts.insert((*name, is_label), Few::One(start));
                }
            }
        }
        let mut seen = HashSet::with_capacity(read.len());
        let mut list = Vec::with_capacity(read.len());
        let mut between: HashMap<(Start, End), Few<u32>> = HashMap::new();
        let mut crossings = HashSet::new();
        // Past the limit nothing is said of the wires, so they are not indexed.
        let read = if overflow { Vec::new() } else { read };
        for wire in read {
            let wire = Wire { start: lift(&aliases, &mut roots, wire.start), ..wire };
            if seen.insert(wire) {
                // The limit keeps the list far below the largest u32.
                let index = u32::try_from(list.len()).unwrap_or(u32::MAX);
                add_index(&mut between, (wire.start, wire.end), index);
                if let (Input::Crossing(_), Start::Value(value)) = (wire.input, wire.start) {
                    crossings.insert((value, wire.end));
                }
                list.push(wire);
            }
        }
        let mut ends: HashMap<(Name, bool), Vec<End>> = HashMap::new();
        for (key, statements) in &nodes {
            for statement in statements {
                let entry = ends.entry(*key).or_default();
                entry.push(End::Node(*statement));
                if structures.contains_key(statement) {
                    entry.push(End::Inside(*statement));
                }
            }
        }
        for output in &signature.outputs {
            ends.entry((output.name, false)).or_default().push(End::Output(output.name));
        }
        let names = defined.into_iter().map(|(id, (name, _))| (id, name)).collect();
        let mut frame = HashMap::with_capacity(signature.params.len() + signature.outputs.len());
        for output in &signature.outputs {
            frame.insert(output.name, "an output");
        }
        // Of an input and an output of one name, the input is said first, as before.
        for param in &signature.params {
            frame.insert(param.name, "an input");
        }
        let structures = structures.into_keys().collect();
        Wires { list, between, crossings, overflow, starts, calls, frame, ends, nodes, structures, inputs, params, places, names }
    }

    fn new_frame(&mut self, parent: u32, structure: Id) -> u32 {
        let index = u32::try_from(self.frames.len()).unwrap_or(NONE);
        self.frames.push(Frame { parent, structure: Some(structure) });
        index
    }

    fn structure_of(&self, frame: u32) -> Option<Id> {
        self.frames.get(frame as usize).and_then(|frame| frame.structure)
    }

    /// Repeats go when every line `x = y` is known (`finish`).
    fn add(&mut self, wire: Wire) {
        if self.list.len() >= self.limit {
            self.overflow = true;
            return;
        }
        self.list.push(wire);
    }

    /// The names of a body, before anything in it reads them: the order of lines has no meaning (5.2).
    fn body(&mut self, body: &'a Body, frame: u32) {
        for statement in &body.statements {
            if let Some(label) = &statement.label {
                self.defined.insert(label.id, (label.name, frame));
                self.labels.insert(label.id);
            }
            for target in targets(statement) {
                if let Line::Name(id, name) = target {
                    // A line that binds an output defines that output (R-2), which is read by its id.
                    let defined = match self.resolved.of(*id) {
                        Meaning::Value(output) => output,
                        _ => *id,
                    };
                    self.defined.entry(defined).or_insert((*name, frame));
                }
            }
            if let Some(key) = designation(self.resolved, statement) {
                self.nodes.entry(key).or_default().push(statement.id);
            }
        }
        for statement in &body.statements {
            self.statement(statement, frame);
        }
    }

    fn statement(&mut self, statement: &'a Statement, frame: u32) {
        let node = End::Node(statement.id);
        match &statement.kind {
            StatementKind::Call(call) => self.call(call, node, frame),
            StatementKind::Gather(_, value) | StatementKind::Until(value) => {
                if let Some(structure) = self.structure_of(frame) {
                    self.read(value, End::Inside(structure), Input::Unnamed, frame);
                }
            }
            StatementKind::Binding { targets, value } => match value {
                Rhs::Operand(operand) => self.operand_line(statement, targets, operand, frame),
                _ => {
                    // A node whose output is an output of the function: the wire goes from it to the frame (R-2).
                    for target in targets.iter() {
                        match target {
                            Line::Name(id, name) => {
                                if let Meaning::Value(output) = self.resolved.of(*id) {
                                    self.wire(Start::Value(output), output, End::Output(*name), Input::Unnamed, frame);
                                }
                            }
                            // An output with no name goes to `next`: its wire starts at the label of the node, if it has one (spec 11).
                            Line::Next(_, carry) => {
                                if let (Some(label), Some(structure)) = (&statement.label, self.structure_of(frame)) {
                                    self.wire(Start::Label(label.id), label.id, End::Inside(structure), Input::Named(*carry), frame);
                                }
                            }
                            Line::Skip(_) => {}
                        }
                    }
                    self.node_value(statement, value, frame);
                }
            },
        }
    }

    /// What a node reads: a call, a construction or a structure.
    fn node_value(&mut self, statement: &'a Statement, value: &'a Rhs, frame: u32) {
        let node = End::Node(statement.id);
        match value {
            Rhs::Operand(_) => {}
            Rhs::Call(call) => self.call(call, node, frame),
            Rhs::Struct(literal) => {
                self.inputs.entry(node).or_default().extend(literal.fields.iter().map(|field| Input::Named(field.name)));
                for field in &literal.fields {
                    self.read(&field.value, node, Input::Named(field.name), frame);
                }
            }
            Rhs::Match(_) | Rhs::Handle(_) | Rhs::Events(_) => {
                self.structures.insert(statement.id, frame);
                match value {
                    // The selector is its input without a name, at place 0 (commands.md 9.2).
                    Rhs::Match(branching) | Rhs::Handle(branching) => {
                        self.number(node, None, 0);
                        self.read(&branching.selector, node, Input::Place(0), frame);
                    }
                    // A notifier by its name, and the duration of the `timeout`, which the text cannot leave out, as `until` (6.5).
                    _ => {
                        for arm in value.arms() {
                            match &arm.pattern {
                                Pattern::Source { source, .. } => {
                                    if let Meaning::Value(defined) = self.resolved.of(source.id) {
                                        self.wire(Start::Value(defined), defined, node, Input::Named(source.first), frame);
                                    }
                                }
                                Pattern::Timeout { duration, .. } => self.read(duration, node, Input::Unnamed, frame),
                                _ => {}
                            }
                        }
                    }
                }
                for arm in value.arms() {
                    let inner = self.new_frame(frame, statement.id);
                    for pattern in arm.patterns() {
                        for binding in pattern.bindings() {
                            self.defined.insert(binding.id, (binding.name, inner));
                        }
                    }
                    self.body(&arm.body, inner);
                    for value in &arm.yields.values {
                        self.read(value, End::Inside(statement.id), Input::Unnamed, inner);
                    }
                }
            }
            Rhs::For(structure) => self.structure(statement, &structure.clauses, &structure.body, frame),
            Rhs::Loop(structure) => self.structure(statement, &structure.clauses, &structure.body, frame),
        }
    }

    fn structure(&mut self, statement: &'a Statement, clauses: &'a [Clause], body: &'a Body, frame: u32) {
        self.structures.insert(statement.id, frame);
        let node = End::Node(statement.id);
        let inner = self.new_frame(frame, statement.id);
        let mut names = Vec::with_capacity(clauses.len());
        for clause in clauses {
            match &clause.kind {
                ClauseKind::In(clause) => {
                    names.push(clause.name);
                    self.defined.insert(clause.id, (clause.name, inner));
                    self.read(&clause.source, node, Input::Named(clause.name), frame);
                    if let Some(end) = &clause.end {
                        self.read(end, node, Input::Named(clause.name), frame);
                    }
                }
                ClauseKind::Carry(carry) => {
                    names.push(carry.name);
                    self.defined.insert(carry.id, (carry.name, inner));
                    self.read(&carry.value, node, Input::Named(carry.name), frame);
                }
            }
        }
        for end in [node, End::Inside(statement.id)] {
            self.inputs.entry(end).or_default().extend(names.iter().map(|name| Input::Named(*name)));
        }
        self.body(body, inner);
    }

    /// A line whose value is an operand: a constant, a second name, a field, or what goes to `next` or to an output.
    fn operand_line(&mut self, statement: &'a Statement, targets: &'a [Line], operand: &'a Operand, frame: u32) {
        let [target] = targets else { return };
        match target {
            Line::Next(_, carry) => {
                if let Some(structure) = self.structure_of(frame) {
                    self.read(operand, End::Inside(structure), Input::Named(*carry), frame);
                }
            }
            Line::Name(id, name) => match (self.resolved.of(*id), operand) {
                (Meaning::Value(output), _) => {
                    // `err = e3` gives the wire of `e3` the name of the output too, which can be read back (5.1, R-2).
                    if let Operand::Path(path) = operand
                        && path.rest.is_empty()
                        && let Meaning::Value(value) = self.resolved.of(path.id)
                    {
                        self.aliases.insert(output, value);
                    }
                    match operand {
                        // An array of wires is drawn as a node with an input per element, at its place (11), as `y = k` for `k = […]`.
                        Operand::Array(_, values) => {
                            let end = End::Output(*name);
                            for (place, value) in (0_u32..).zip(values) {
                                self.number(end, None, place);
                                self.read(value, end, Input::Place(place), frame);
                            }
                        }
                        _ => self.read(operand, End::Output(*name), Input::Unnamed, frame),
                    }
                }
                // `x = y`: the wire of `y` goes on under a second name (5.1). `k = step.low` reads a field: `k` is a value of its own, whose wire
                // starts here. Either way the wire of `y` or `step` enters this frame.
                (_, Operand::Path(path)) => {
                    if let Meaning::Value(value) = self.resolved.of(path.id) {
                        if path.rest.is_empty() {
                            self.aliases.insert(*id, value);
                        }
                        self.enter(value, frame);
                    }
                }
                // A constant node: an array of wires is built here, each element at its place (11).
                (_, Operand::Array(_, values)) => {
                    let node = End::Node(statement.id);
                    for (place, value) in (0_u32..).zip(values) {
                        self.number(node, None, place);
                        self.read(value, node, Input::Place(place), frame);
                    }
                }
                _ => self.read(operand, End::Node(statement.id), Input::Unnamed, frame),
            },
            Line::Skip(_) => {}
        }
    }

    fn call(&mut self, call: &'a Call, node: End, frame: u32) {
        self.calls.insert(node);
        let resolved = self.resolved.call(call.id);
        let params = resolved.and_then(|resolved| self.params(resolved.callee));
        if let Some((_, known, _)) = &params {
            self.params.insert(node, Rc::clone(known));
        }
        let terminals = resolved.map_or(&[][..], |resolved| &resolved.terminals[..]);
        let variant = resolved.is_some_and(|resolved| matches!(resolved.callee, Meaning::Variant { .. }));
        // The values given so far to the variadic parameter: the next one is at that place (11).
        let mut variadic = 0_u32;
        for (index, arg) in call.args.iter().enumerate() {
            match arg {
                Arg::Value { name, value, .. } => {
                    if let Some(name) = name
                        && !params.as_ref().is_some_and(|(_, known, _)| known.contains(name))
                    {
                        // A field of `string.format` is an input that only its argument names; the others are in `params`.
                        self.inputs.entry(node).or_default().insert(Input::Named(*name));
                    }
                    let input = match (name, terminals.get(index), &params) {
                        (Some(name), _, _) => Input::Named(*name),
                        (None, Some(Terminal::Param(position)), Some((list, _, at))) => match list.get(*position as usize) {
                            Some(param) if *at == Some(*position) => {
                                let input = Input::Value(*param, variadic);
                                variadic = variadic.saturating_add(1);
                                input
                            }
                            Some(param) => Input::Named(*param),
                            None => Input::Unnamed,
                        },
                        // A value of a variant, by its place among them (11); no other call numbers its inputs.
                        (None, Some(Terminal::Param(position)), None) if variant => Input::Place(*position),
                        (None, _, _) => Input::Unnamed,
                    };
                    match input {
                        Input::Value(param, place) => self.number(node, Some(param), place),
                        Input::Place(place) => self.number(node, None, place),
                        _ => {}
                    }
                    self.read(value, node, input, frame);
                }
                Arg::After { refs, .. } => {
                    for order in refs {
                        match order {
                            OrderRef::Value(value) => self.read(value, node, Input::After, frame),
                            OrderRef::Label(label) => {
                                if let Meaning::Label(target) = self.resolved.of(label.id) {
                                    self.wire(Start::Label(target), target, node, Input::After, frame);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// `place` is a place that `node` numbers, of `param` or among its inputs without a name (11).
    fn number(&mut self, node: End, param: Option<Name>, place: u32) {
        let count = self.places.entry((node, param)).or_insert(0);
        *count = (*count).max(place.saturating_add(1));
    }

    /// The names of the parameters of what a call reaches, in order and as a set, made once for each.
    fn params(&mut self, callee: Meaning) -> Option<Params> {
        let key = match callee {
            Meaning::Function { library, name } => Callee::Function(library, name),
            Meaning::Primitive { library, name } => Callee::Primitive(library, name),
            _ => return None,
        };
        if let Some((list, set, variadic)) = self.callees.get(&key) {
            return Some((Rc::clone(list), Rc::clone(set), *variadic));
        }
        let place = |position: Option<usize>| position.and_then(|position| u32::try_from(position).ok());
        let (params, variadic): (Rc<[Name]>, Option<u32>) = match key {
            Callee::Function(library, name) => {
                let function = self.context.declared.get(library as usize)?.functions.get(&name)?;
                (function.params.iter().map(|param| param.name).collect(), place(function.params.iter().position(|param| param.variadic)))
            }
            Callee::Primitive(library, name) => {
                let primitive = self.context.primitives.get(library, name)?;
                let variadic =
                    self.context.primitives.signature(library, name).and_then(|signature| signature.params.iter().position(|param| param.variadic));
                (primitive.params.iter().map(|(name, _)| *name).collect(), place(variadic))
            }
        };
        let set: Rc<HashSet<Name>> = Rc::new(params.iter().copied().collect());
        self.callees.insert(key, (Rc::clone(&params), Rc::clone(&set), variadic));
        Some((params, set, variadic))
    }

    fn read(&mut self, operand: &'a Operand, end: End, input: Input, frame: u32) {
        match operand {
            Operand::Path(path) => {
                if let Meaning::Value(value) = self.resolved.of(path.id) {
                    self.wire(Start::Value(value), value, end, input, frame);
                }
            }
            Operand::Array(_, values) => {
                for value in values {
                    self.read(value, end, input, frame);
                }
            }
            Operand::Bracket(id, _) => {
                if let Meaning::ArrayOfValue(value) = self.resolved.of(*id) {
                    self.wire(Start::Value(value), value, end, input, frame);
                }
            }
            Operand::Number(..) | Operand::Text(..) | Operand::Bool(..) | Operand::None(_) | Operand::Hole(_) => {}
        }
    }

    /// The wire from what `defined` defines to `end` in `frame`, and one more for each edge that it crosses on its way there.
    fn wire(&mut self, start: Start, defined: Id, end: End, input: Input, frame: u32) {
        if self.overflow || !self.records(defined) {
            return;
        }
        self.add(Wire { start, end, input, frame });
        self.cross(start, defined, frame);
    }

    /// A line `x = y` draws nothing, but the wire of `y` still has to reach its frame.
    fn enter(&mut self, value: Id, frame: u32) {
        if !self.overflow && self.records(value) {
            self.cross(Start::Value(value), value, frame);
        }
    }

    /// A notch of `layout` has `value` enter `structure`, whether or not something inside reads it (11).
    fn enter_structure(&mut self, value: Id, structure: Id) {
        if let Some(&frame) = self.structures.get(&structure).filter(|_| !self.overflow && self.records(value)) {
            let start = Start::Value(value);
            // One that something reads has its wire already, which `finish` keeps once.
            self.add(Wire { start, end: End::Node(structure), input: Input::Crossing(value), frame });
            self.cross(start, value, frame);
        }
    }

    /// Whether the wires of what `defined` defines are made: none on the first walk, and on the second only those that an entry names.
    fn records(&self, defined: Id) -> bool {
        self.wanted.as_ref().is_some_and(|wanted| wanted.contains(&defined))
    }

    /// From `frame` out to the frame where the value is defined, one wire per edge: to the structure, by the name of the value.
    fn cross(&mut self, start: Start, defined: Id, mut frame: u32) {
        let Some((_, home)) = self.defined.get(&defined).copied() else { return };
        let input = match start {
            Start::Value(_) => Input::Crossing(defined),
            // The input of a structure is a name, and a label has none to give it.
            Start::Label(_) => Input::Unnamed,
        };
        while frame != home {
            let Some(Frame { parent, structure: Some(structure) }) = self.frames.get(frame as usize).copied() else { return };
            if !self.crossed.insert((start, frame)) {
                return;
            }
            self.add(Wire { start, end: End::Node(structure), input, frame: parent });
            frame = parent;
        }
    }
}

/// How a `layout` entry names the node of this line, if it draws one (spec 11): by its label, or by the name of its line.
fn designation(resolved: &Resolved, statement: &Statement) -> Option<(Name, bool)> {
    let draws = match &statement.kind {
        StatementKind::Call(_) => true,
        StatementKind::Gather(_, _) | StatementKind::Until(_) => false,
        StatementKind::Binding { targets, value: Rhs::Operand(operand) } => match operand {
            // `x = y` gives a value a second name, and `k = step.low` reads a field: neither draws a node.
            Operand::Path(path) if path.rest.is_empty() => false,
            Operand::Path(path) if matches!(resolved.of(path.id), Meaning::Value(_)) => false,
            // A constant that goes to an output, or to nothing, is a terminal (R-4).
            _ => first_name(targets).is_some_and(|(id, _)| !matches!(resolved.of(id), Meaning::Value(_))),
        },
        StatementKind::Binding { .. } => true,
    };
    if !draws {
        return None;
    }
    match (&statement.label, first_name(targets(statement))) {
        (Some(label), _) => Some((label.name, true)),
        (None, Some((_, name))) => Some((name, false)),
        (None, None) => None,
    }
}

fn targets(statement: &Statement) -> &[Line] {
    match &statement.kind {
        StatementKind::Binding { targets, .. } => targets,
        _ => &[],
    }
}

/// The first output of a line that is neither `_` nor `next x` (spec 11).
fn first_name(targets: &[Line]) -> Option<(Id, Name)> {
    targets.iter().find_map(|target| match target {
        Line::Name(id, name) => Some((*id, *name)),
        Line::Skip(_) | Line::Next(..) => None,
    })
}
