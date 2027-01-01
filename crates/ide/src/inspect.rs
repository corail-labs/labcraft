//! `Inspector` (ide.md 4): what the selection is, or the function itself, as sections of fields (`kit_shell::inspector`), and
//! the command that each field changed asks for. The elements of the front panel are in `panel_edit.rs`.

use std::collections::{BTreeSet, HashMap};

use kit_i18n::{en, tc, text, tf, tl, tn};
use kit_shell::inspector::{self, Field, Page, Section};
use labcraft_diagram::{Drawing, Overlay, Placed};
use labcraft_engine::view::{Listed, Published, Selection, Shown};
use labcraft_types::WireName;
use labcraft_types::listing::Slot;
use serde_json::{Value, json};

use crate::panels::{Asked, Callable, Callables};

/// The node or the terminal that the `Inspector` of a function showed last: its number, which the ids of its fields are made of,
/// and the names that it goes by, the one shown first. The user can rename it, and go on in its next field before the session answers.
#[derive(Debug, Default)]
pub struct Inspected {
    number: u64,
    names: Vec<String>,
}

impl Inspected {
    /// The user renamed nodes or terminals of the function, each from a name to another.
    pub fn follow(&mut self, renamed: &[(String, String)]) {
        let names: Vec<String> = renamed.iter().filter(|(from, _)| self.names.contains(from)).map(|(_, to)| to.clone()).collect();
        self.names.extend(names);
    }

    /// The number of the node or the terminal `name`, shown now: a new one, unless it is the one shown last.
    fn number_of(&mut self, name: &str) -> u64 {
        match self.names.iter().position(|known| known == name) {
            // Another node can take the names that it had before.
            Some(at) => {
                self.names.drain(..at);
            }
            None => {
                self.number += 1;
                self.names = vec![name.to_owned()];
            }
        }
        self.number
    }
}

/// `Inspector`: what the selection of the window `shown` is (ide.md 4): one node, one wire (its whole value), one terminal of
/// the frame, several; nothing selected, the function itself. What a field changes is the command of the same gesture.
/// `inspected`: the node last shown of each function; `editable_panel`: whether the elements of the panel can be edited,
/// outside a run and a lock (ide.md 3); `folded`: the sections folded, which the window keeps
/// ([`crate::Prefs::folded_sections`]).
pub fn inspector(
    ui: &mut egui::Ui,
    view: &Published,
    shown: &Shown,
    callables: &Callables,
    inspected: &mut HashMap<String, Inspected>,
    editable_panel: bool,
    folded: &mut BTreeSet<String>,
) -> Vec<Asked> {
    // A function of a shipped library shows what it is, and nothing of it is edited (ide.md 4).
    let shipped = shown.function.as_deref().is_some_and(|function| view.is_shipped(function));
    let mut page = Page { enabled: !shipped, folded };
    // The fields of each function keep their own typed text: a text typed for one never goes to the next shown.
    let asked = ui.push_id(("function", &shown.function), |ui| inspector_of(ui, &mut page, view, shown, callables, inspected, editable_panel));
    if shipped { Vec::new() } else { asked.inner }
}

/// What a selection is, for the `Inspector` and the help.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Selected<'a> {
    Node(&'a str),
    /// One value, by one branch or by every wire of it: its index in [`Drawing::groups`].
    Wire(usize),
    /// A terminal of the frame of the function.
    Terminal(&'a str),
    /// Of several, how many of each: nodes, values, terminals.
    Several(usize, usize, usize),
}

impl<'a> Selected<'a> {
    pub fn of(selection: &'a Selection, drawing: &Drawing) -> Selected<'a> {
        let named = |name| drawing.groups.iter().position(|group| group.wire.as_ref().is_some_and(|wire| wire.named.contains(name)));
        let values: BTreeSet<usize> = selection.wires.iter().filter_map(named).collect();
        match (selection.nodes.as_slice(), values.first(), selection.terminals.as_slice()) {
            ([node], None, []) => Selected::Node(node),
            ([], Some(&group), []) if values.len() == 1 => Selected::Wire(group),
            ([], None, [terminal]) => Selected::Terminal(terminal),
            (nodes, _, terminals) => Selected::Several(nodes.len(), values.len(), terminals.len()),
        }
    }
}

/// What is left of `selection` once `drawing` has lost some of what it names: what is deleted, or goes by an undo or a change of the file, is
/// selected no more (ide.md 4). None when all of it is there.
pub(crate) fn still_drawn(selection: &Selection, drawing: &Drawing) -> Option<Selection> {
    let node = |name: &String| drawing.placed.iter().any(|placed| placed.name == *name);
    let wire = |name: &WireName| drawing.groups.iter().any(|group| group.wire.as_ref().is_some_and(|wire| wire.named.contains(name)));
    let terminal = |name: &String| drawing.hints.iter().any(|hint| hint.selects.as_ref() == Some(name));
    if selection.nodes.iter().all(node) && selection.wires.iter().all(wire) && selection.terminals.iter().all(terminal) {
        return None;
    }
    let mut left = selection.clone();
    left.nodes.retain(node);
    left.wires.retain(wire);
    left.terminals.retain(terminal);
    Some(left)
}

/// [`inspector`], whose fields edit when the page is enabled.
fn inspector_of(
    ui: &mut egui::Ui,
    page: &mut Page<'_>,
    published: &Published,
    shown: &Shown,
    callables: &Callables,
    inspected: &mut HashMap<String, Inspected>,
    editable_panel: bool,
) -> Vec<Asked> {
    let Some(function) = &shown.function else {
        page.show(ui, (tl!("Nothing shown"), ""), &[]);
        return Vec::new();
    };
    // One of a shipped library, opened read only, has its file too.
    let listed = published.functions.iter().chain(&published.shipped).find(|listed| listed.function == *function);
    let own = listed.and_then(|listed| callables.of_file(&listed.file));
    let selection = &shown.selection;
    // Elements of the panel selected (ide.md 3).
    if selection.function == *function && !selection.elements.is_empty() {
        page.enabled &= editable_panel;
        return crate::panel_edit::of_selection(ui, page, published, shown, function);
    }
    // None for a function of a shipped library, whose answers are dropped.
    let file = crate::file_of(published, function).unwrap_or_default();
    let drawing = shown.drawing.as_deref();
    let (Some(drawing), true) = (drawing, selection.function == *function && !selection.is_empty()) else {
        let answers = of_function(ui, page, listed, shown, function, own);
        return answers.into_iter().filter_map(|answer| function_asked(answer, &file)).collect();
    };
    let overlay = shown.overlay.as_deref();
    let nodes_asked = |answers: Vec<inspector::Answer>| -> Vec<Asked> {
        in_turn(answers).into_iter().filter_map(|answer| asked_of(answer, &file, &selection.nodes, drawing)).collect()
    };
    let asked = match Selected::of(selection, drawing) {
        Selected::Node(node) => {
            let number = inspected.entry(function.clone()).or_default().number_of(node);
            nodes_asked(of_node(ui, page, drawing, overlay, (own, node, number)))
        }
        Selected::Wire(group) => {
            // "Arrange this wire" (notation 2.4): every wire of the value that the file routes.
            let answers = of_wire(ui, page, drawing, overlay, group);
            answers.into_iter().filter_map(|_| wire_arranged(drawing, group, &file)).collect()
        }
        Selected::Terminal(terminal) => {
            let slot = own.and_then(|own| own_terminal(own, terminal));
            let height = height_of(drawing, terminal);
            let number = inspected.entry(function.clone()).or_default().number_of(terminal);
            // A drawing kept shows the input as it was: its default is that of the file (ide.md 3).
            let now = listed.filter(|_| shown.kept);
            let default = match (now, terminal.strip_prefix("input ")) {
                (Some(now), Some(input)) => {
                    now.defaults.iter().find(|(name, _)| name == input).map(|(_, default)| default.clone()).unwrap_or_default()
                }
                _ => labcraft_editor::frame_default(drawing, terminal),
            };
            let had_default = !default.is_empty();
            // Its type is always that of the file: the drawing has none for a name that is not known (notation 3.4).
            let ty = slot.map(|slot| element_type(&slot.ty).unwrap_or(&slot.ty));
            let answers = in_turn(of_terminal(ui, page, drawing, (terminal, number, height), slot, (ty, default)));
            let (at, slot) = ((terminal, height.map(|height| height.y)), slot.map(|slot| slot.ty.as_str()));
            answers.into_iter().filter_map(|answer| terminal_asked(answer, &file, at, slot, had_default)).collect()
        }
        Selected::Several(nodes, values, terminals) => {
            let counts = [
                (nodes, tn!(nodes, "{n} node", "{n} nodes")),
                (values, tn!(values, "{n} wire", "{n} wires")),
                (terminals, tn!(terminals, "{n} terminal", "{n} terminals")),
            ];
            let counts: Vec<String> = counts.into_iter().filter(|(count, _)| *count > 0).map(|(_, said)| said).collect();
            let placed: Vec<&Placed> = selection.nodes.iter().filter_map(|name| drawing.placed.iter().find(|placed| placed.name == *name)).collect();
            let sections = if placed.is_empty() { Vec::new() } else { vec![Section::titled(PLACEMENT, placement(&placed, None))] };
            nodes_asked(page.show(ui, (&counts.join(", "), tl!("selection")), &sections))
        }
    };
    // What the drawing shows is edited as it is drawn: not from a drawing kept, but for an input (ide.md 3).
    let on_drawing = |asked| match asked {
        Asked::Command(id, params) => Asked::OnDrawing { function: function.clone(), id, params },
        asked => asked,
    };
    asked.into_iter().map(on_drawing).collect()
}

/// Whether a command of the `Inspector` changes the kind, the type or the default of an input and nothing else: they are in the
/// signature, which the file has whatever a drawing kept shows (ide.md 3).
pub(crate) fn edits_an_input(id: &str, params: &Value) -> bool {
    match id {
        "signature.set_type" | "signature.set_default" => {
            params.get("terminal").and_then(Value::as_str).is_some_and(|terminal| terminal.starts_with("input "))
        }
        "commands.batch" => params.get("commands").and_then(Value::as_array).is_some_and(|commands| {
            let each = |command: &Value| Some(edits_an_input(command.get("id")?.as_str()?, command.get("params")?));
            !commands.is_empty() && commands.iter().all(|command| each(command) == Some(true))
        }),
        _ => false,
    }
}

/// The answers of one frame, in the order of their commands. A click that leaves a field where a text was typed gives both:
/// the click first, on what the thing is still called, then the text, which can rename it. A place typed fixes the thing, so
/// that `Fixed` has nothing to add, and `Automatic` takes that place away. Nothing is written of a thing removed.
pub(crate) fn in_turn(mut answers: Vec<inspector::Answer>) -> Vec<inspector::Answer> {
    use inspector::Answer;
    if let Some(at) = answers.iter().position(|answer| matches!(answer, Answer::Pressed { key } if key == "remove")) {
        return vec![answers.swap_remove(at)];
    }
    let placed = |answer: &Answer| matches!(answer, Answer::Integer { key, .. } if key == "x" || key == "y");
    if answers.iter().any(placed)
        && let Some(fixed) = answers.iter().find_map(position_of)
    {
        answers.retain(|answer| if fixed { position_of(answer).is_none() } else { !placed(answer) });
    }
    answers.sort_by_key(|answer| matches!(answer, Answer::Text { .. }));
    answers
}

/// The command that gives the wires of the value `group` that the file routes back to the automatic routing.
fn wire_arranged(drawing: &Drawing, group: usize, file: &str) -> Option<Asked> {
    let wire = drawing.groups.get(group).and_then(|group| group.wire.as_ref())?;
    let wires: Vec<&String> = wire.entries.iter().zip(&wire.vias).filter(|(_, via)| **via).filter_map(|(entry, _)| entry.as_ref()).collect();
    // No wire named would arrange the whole function.
    (!wires.is_empty()).then(|| Asked::Command("layout.arrange".to_owned(), json!({ "file": file, "wires": wires })))
}

/// The titles of the sections, which the window keeps for those folded: the same thing has the same title everywhere.
pub(crate) const PLACEMENT: &str = en!("Placement");
const DOCUMENTATION: &str = en!("Documentation");
const LAST_RUN: &str = en!("Last run");

/// The field "Position", its key and its options: placed by the drawing, or fixed by `layout` (notation 2.4).
const POSITION: &str = "position";
const POSITIONS: [&str; 2] = [en!("Automatic"), en!("Fixed")];

/// The option that all of `chosen` have: none when they differ.
fn shared(mut chosen: impl Iterator<Item = Option<usize>>) -> Option<usize> {
    let first = chosen.next()??;
    chosen.all(|other| other == Some(first)).then_some(first)
}

/// The field "Position" of things of which each is fixed or not: neither option when they differ.
pub(crate) fn position_field(fixed: impl Iterator<Item = bool>) -> Field {
    Field::choice(tl!("Position"), POSITION, &POSITIONS.map(text), shared(fixed.map(|fixed| Some(usize::from(fixed)))))
}

/// What the user chose in the field "Position", when the answer is of that field: whether it is `Fixed`.
pub(crate) fn position_of(answer: &inspector::Answer) -> Option<bool> {
    match answer {
        inspector::Answer::Choice { key, chosen } if key == POSITION => Some(POSITIONS.get(*chosen) == Some(&"Fixed")),
        _ => None,
    }
}

/// The views a node can have, in the order of the inspector: `node.set_view` takes them so.
const VIEWS: [&str; 3] = ["default", "standard", "compact"];

/// The fields of the place of nodes, `at` for one, and of their view (notation 2.4).
fn placement(placed: &[&Placed], at: Option<(i64, i64)>) -> Vec<Field> {
    let mut fields = vec![position_field(placed.iter().map(|placed| placed.at.is_some()))];
    // In units of the notation, from the corner of the frame, as `layout` writes it (spec 11); a value typed fixes it.
    if let Some((x, y)) = at {
        fields.push(Field::integers(tl!("Place"), [("X", "x", x), ("Y", "y", y)]));
    }
    let view = |placed: &Placed| VIEWS.iter().position(|view| *view == placed.view || (view == &"default" && placed.view.is_empty()));
    let chosen = shared(placed.iter().map(|placed| view(placed)));
    fields.push(Field::choice(tc!("how a node is drawn", "View"), "view", &[tl!("Default"), tl!("Standard"), tl!("Compact")], chosen));
    fields
}

/// The command that a field edited asks for, on the nodes selected.
fn asked_of(answer: inspector::Answer, file: &str, nodes: &[String], drawing: &Drawing) -> Option<Asked> {
    if let Some(fixed) = position_of(&answer) {
        let arrange = || Some(Asked::Command("layout.arrange".to_owned(), json!({ "file": file, "nodes": nodes })));
        return if fixed { fixed_where_drawn(file, nodes, drawing) } else { arrange() };
    }
    match answer {
        inspector::Answer::Integer { key, value } => {
            // One node: its place in its frame, the other coordinate as it is (spec 11).
            let [node] = nodes else { return None };
            let at = drawing.placed.iter().position(|placed| placed.name == *node)?;
            let (x, y) = place_in_frame(drawing, at)?;
            let at = if key == "x" { [value, y] } else { [x, value] };
            Some(Asked::Command("node.place".to_owned(), json!({ "file": file, "node": node, "at": at })))
        }
        inspector::Answer::Choice { key, chosen } if key == "view" => {
            let view = VIEWS.get(chosen)?;
            Some(Asked::Command("node.set_view".to_owned(), json!({ "file": file, "nodes": nodes, "view": view })))
        }
        inspector::Answer::Choice { .. } | inspector::Answer::Pressed { .. } => None,
        // The name of a value that the node gives.
        inspector::Answer::Text { key, value: name } => {
            let value = key.strip_prefix(VALUE).filter(|_| !name.trim().is_empty())?;
            Some(Asked::Command("value.rename".to_owned(), json!({ "file": file, "value": value, "name": name.trim() })))
        }
    }
}

/// `node.place` of each of `nodes` that is free, where it is drawn: several in one batch, one step.
fn fixed_where_drawn(file: &str, nodes: &[String], drawing: &Drawing) -> Option<Asked> {
    let mut places = places_of_free(drawing, file, |placed| nodes.contains(&placed.name));
    if places.len() < 2 {
        return places.pop().map(|place| Asked::Command("node.place".to_owned(), place));
    }
    let commands: Vec<Value> = places.into_iter().map(|place| json!({ "id": "node.place", "params": place })).collect();
    Some(Asked::Command("commands.batch".to_owned(), json!({ "commands": commands, "label": en!("Fix nodes") })))
}

/// The parameters of a `node.place` where it is drawn, for each free node of `file` that `wanted` takes.
pub(crate) fn places_of_free(drawing: &Drawing, file: &str, wanted: impl Fn(&Placed) -> bool) -> Vec<Value> {
    let free = drawing.placed.iter().enumerate().filter(|(_, placed)| placed.at.is_none() && wanted(placed));
    free.filter_map(|(at, placed)| {
        let (x, y) = place_in_frame(drawing, at)?;
        Some(json!({ "file": file, "node": placed.name, "at": [x, y] }))
    })
    .collect()
}

/// What the key of the field of the name of a value starts with, before the value.
const VALUE: &str = "value ";

/// The names of the values that a node gives, each a field (ide.md 4; #741): "Name" for its only one, the name of its
/// output otherwise. That of an output of the function is not edited there: `signature.rename` changes it. A node that
/// gives no value with a name, a structure with its label, has none: the header says how commands name it.
fn name_fields(drawing: &Drawing, placed: usize, own: Option<&Callable>) -> Vec<Field> {
    let given: Vec<&labcraft_diagram::Port> = labcraft_editor::values_of(drawing, placed).collect();
    let field = |label: &str, value: &str| {
        if own.is_some_and(|own| own.typed.outputs.iter().any(|output| output.name == value)) {
            Field::new(label, value)
        } else {
            Field::text(label, format!("{VALUE}{value}"), value, tl!("a name"))
        }
    };
    match given.as_slice() {
        [] => Vec::new(),
        [only] => vec![field(tl!("Name"), &only.value)],
        // Each under the name of its output, `value` and `err` of `string.to_f64`.
        several => several.iter().map(|port| field(if port.caption.is_empty() { tl!("Value") } else { &port.caption }, &port.value)).collect(),
    }
}

/// Where a node is in its frame, in units: where `layout` fixes it, else where the automatic placement puts it.
fn place_in_frame(drawing: &Drawing, at: usize) -> Option<(i64, i64)> {
    let (x, y) = drawing.in_frame(at)?;
    Some(((x + 50).div_euclid(100), (y + 50).div_euclid(100)))
}

/// What the key of the type of a terminal starts with in the inspector of the function, before the terminal.
const TYPE_OF: &str = "type of ";

/// The command of a field of the inspector of the function (notation 2.4): its documentation, the type of a terminal, a new
/// terminal.
fn function_asked(answer: inspector::Answer, file: &str) -> Option<Asked> {
    match answer {
        inspector::Answer::Text { key, value } if key == "doc" => {
            Some(Asked::Command("function.set_doc".to_owned(), json!({ "file": file, "doc": value })))
        }
        // A name with no type: the list of types (decision of the owner, 2026-11-19).
        inspector::Answer::Text { key, value } if !value.trim().is_empty() && !crate::types::has_type(&value) => {
            let (name, default) = crate::types::name_and_default(&value);
            let side = if key == "add input" { "input" } else { "output" };
            Some(Asked::PickType { file: file.to_owned(), terminal: format!("{side} {name}"), default, add: true })
        }
        inspector::Answer::Text { key, value } if !value.trim().is_empty() => {
            let params = crate::terminal_params(file, key == "add input", &value);
            Some(Asked::Command("signature.add".to_owned(), params))
        }
        inspector::Answer::Pressed { key } => {
            let terminal = key.strip_prefix(TYPE_OF)?.to_owned();
            Some(Asked::PickType { file: file.to_owned(), terminal, default: None, add: false })
        }
        _ => None,
    }
}

/// The type of a terminal of the function of `file` (`input stop`) as its signature writes it: `element bool` for an element
/// parameter (spec 10.1).
pub(crate) fn own_slot<'a>(callables: &'a Callables, file: &str, terminal: &str) -> Option<&'a str> {
    own_terminal(callables.of_file(file)?, terminal).map(|slot| slot.ty.as_str())
}

/// A terminal of a function (`input stop`), as `functions.list` gives it.
fn own_terminal<'a>(own: &'a Callable, terminal: &str) -> Option<&'a Slot> {
    let (side, name) = terminal.split_once(' ')?;
    let typed = &own.typed;
    let slots = if side == "input" { &typed.inputs } else { &typed.outputs };
    slots.iter().find(|slot| slot.name == name)
}

/// The type of an element parameter without its `element` (`element bool` gives `bool`); none for a value parameter.
pub(crate) fn element_type(slot: &str) -> Option<&str> {
    slot.strip_prefix("element ")
}

/// The field "Kind" of an input of the function: a value, or an element of the caller (spec 10.1, #525).
const PARAMETER_KINDS: [&str; 2] = [en!("Value"), en!("Element")];

/// The command of a field of the inspector of a terminal of the frame of the function (ide.md 4), `height` where it is on
/// its edge. `slot`: its type as the signature writes it; `had_default`: whether it has a default, which an element parameter
/// cannot keep.
fn terminal_asked(
    answer: inspector::Answer,
    file: &str,
    (terminal, height): (&str, Option<i64>),
    slot: Option<&str>,
    had_default: bool,
) -> Option<Asked> {
    let command = |id: &str, mut params: Value| {
        if let Some(object) = params.as_object_mut() {
            object.insert("file".to_owned(), json!(file));
            object.insert("terminal".to_owned(), json!(terminal));
        }
        Some(Asked::Command(id.to_owned(), params))
    };
    if let Some(fixed) = position_of(&answer) {
        let arrange = || Some(Asked::Command("layout.arrange".to_owned(), json!({ "file": file, "terminals": [terminal] })));
        return if fixed { command("terminal.move", json!({ "y": height? })) } else { arrange() };
    }
    match answer {
        inspector::Answer::Text { key, value } => match key.as_str() {
            "name" if !value.trim().is_empty() => command("signature.rename", json!({ "name": value.trim() })),
            // An empty default makes the input required.
            "default" => {
                let default = if value.trim().is_empty() { Value::Null } else { json!(value.trim()) };
                command("signature.set_default", json!({ "default": default }))
            }
            // An empty text removes the description.
            "description" => command("signature.set_doc", json!({ "doc": value })),
            _ => None,
        },
        inspector::Answer::Pressed { key } if key == "remove" => command("signature.remove", json!({})),
        inspector::Answer::Integer { key, value } if key == "y" => command("terminal.move", json!({ "y": value })),
        // Value or element (#525): the type stays, `element` before it or not; an input with a default loses it in the same
        // step, since an element parameter has none (spec 14.2; decision of the owner, 2026-12-05).
        inspector::Answer::Choice { key, chosen } if key == "kind" => {
            let slot = slot.filter(|slot| !slot.is_empty())?;
            let element = PARAMETER_KINDS.get(chosen) == Some(&"Element");
            let bare = match element_type(slot) {
                Some(_) if element => return None,
                Some(bare) => bare,
                None if element => slot,
                None => return None,
            };
            let ty = if element { format!("element {bare}") } else { bare.to_owned() };
            let set_type = json!({ "file": file, "terminal": terminal, "type": ty });
            if !(element && had_default) {
                return Some(Asked::Command("signature.set_type".to_owned(), set_type));
            }
            let clear = json!({ "file": file, "terminal": terminal, "default": null });
            let commands = json!([{ "id": "signature.set_default", "params": clear }, { "id": "signature.set_type", "params": set_type }]);
            Some(Asked::Command("commands.batch".to_owned(), json!({ "commands": commands, "label": en!("Make an element parameter") })))
        }
        inspector::Answer::Pressed { key } if key == "pick type" => {
            Some(Asked::PickType { file: file.to_owned(), terminal: terminal.to_owned(), default: None, add: false })
        }
        _ => None,
    }
}

/// The inspector of the function itself: its documentation and the types of its terminals, which edit, and "Add input", "Add
/// output" under them.
fn of_function(
    ui: &mut egui::Ui,
    page: &mut Page<'_>,
    listed: Option<&Listed>,
    shown: &Shown,
    function: &str,
    own: Option<&Callable>,
) -> Vec<inspector::Answer> {
    let mut fields = Vec::new();
    if let Some(listed) = listed {
        fields.push(Field::code(tl!("File"), listed.file.as_str()));
        if listed.errors + listed.warnings > 0 {
            let errors = tn!(listed.errors, "{n} error", "{n} errors");
            let warnings = tn!(listed.warnings, "{n} warning", "{n} warnings");
            fields.push(Field::new(tl!("Problems"), format!("{errors}, {warnings}")));
        }
    }
    if let Some(callable) = own {
        fields.push(Field::boxed(tl!("Signature"), callable.signature.as_str()));
    }
    let mut sections = vec![Section::plain(fields)];
    if let Some(callable) = own {
        // Not before the window knows it: an empty field would write over the documentation of the file.
        if !callable.doc_left_out {
            let doc = callable.doc.as_deref().unwrap_or_default();
            let hint = tl!("What the function does (Ctrl+Enter writes it)");
            sections.push(doc_section(page.enabled, DOCUMENTATION, ("doc", doc), hint));
        }
        let mut terminals = Vec::new();
        for (input, slots) in [(true, &callable.typed.inputs), (false, &callable.typed.outputs)] {
            for slot in slots {
                let name = &slot.name;
                let terminal = format!("{} {name}", if input { "input" } else { "output" });
                let shown = if input { tf!("input {name}", name) } else { tf!("output {name}", name) };
                terminals.push(Field::opens(&shown, format!("{TYPE_OF}{terminal}"), slot.ty.as_str()));
            }
        }
        terminals.push(Field::text(tc!("a row of Inspector", "Add input"), "add input", "", tl!("name, or name = 12 V")));
        terminals.push(Field::text(tc!("a row of Inspector", "Add output"), "add output", "", tl!("name, then Enter")));
        sections.push(Section::titled(en!("Terminals"), terminals));
    }
    if let Some(drawing) = &shown.drawing {
        // In units of the notation, as `layout` writes `frame size` (spec 11); the drawing counts hundredths.
        let frame = Field::new(tl!("Frame"), format!("{} × {}", drawing.width / 100, drawing.height / 100));
        sections.push(Section::titled(en!("Drawing"), vec![frame, Field::new(tl!("Nodes"), drawing.placed.len().to_string())]));
    }
    page.show(ui, (function, tl!("function")), &sections)
}

/// A documentation, or a description, in a field of several lines. One with a line that `functions.list` cut is shown, not
/// edited, since the field would write it cut: it says where it is edited, unless nothing of it is (a shipped library).
fn doc_section(enabled: bool, title: &str, (key, doc): (&str, &str), hint: impl Into<String>) -> Section {
    let (fields, text) = match doc.lines().any(labcraft_types::is_cut) {
        true if enabled => {
            let view = tl!("Text");
            let cut = if title == DOCUMENTATION {
                tf!("A line of this documentation is too long to edit here: edit it in the {view} view", view)
            } else {
                tf!("A line of this description is too long to edit here: edit it in the {view} view", view)
            };
            (Vec::new(), Some(format!("{doc}\n\n{cut}")))
        }
        true => (Vec::new(), Some(doc.to_owned())),
        false => (vec![Field::text_lines(text(title), key, doc, hint)], None),
    };
    Section { title: Some(title.to_owned()), fields, text }
}

/// The node `name` of `drawing`: its place in `Drawing::placed`, itself, and what it calls or is, as its title says it.
pub(crate) fn node_of<'a>(drawing: &'a Drawing, name: &str) -> Option<(usize, &'a Placed, &'a str)> {
    let (at, placed) = drawing.placed.iter().enumerate().find(|(_, placed)| placed.name == name)?;
    let titled = drawing.groups.iter().find(|group| group.placed == Some(at) && group.is_node());
    Some((at, placed, titled.map(|group| group.title.as_str()).unwrap_or_default()))
}

/// The inspector of one node: the names of its values, which edit, what it calls, the values of the last run on the wires it
/// gives, and where it is (ide.md 4). What the function that it calls is, the help says ([`crate::help`]).
fn of_node(
    ui: &mut egui::Ui,
    page: &mut Page<'_>,
    drawing: &Drawing,
    overlay: Option<&Overlay>,
    (own, name, number): (Option<&Callable>, &str, u64),
) -> Vec<inspector::Answer> {
    let Some((placed_at, placed, calls)) = node_of(drawing, name) else {
        return page.show(ui, (name, tl!("node")), &[]);
    };
    let mut fields = name_fields(drawing, placed_at, own);
    if !calls.is_empty() {
        fields.push(Field::code(tl!("Calls"), calls));
    }
    if placed.line > 0 {
        fields.push(Field::new(tl!("Line"), placed.line.to_string()));
    }
    let mut sections = vec![Section::plain(fields)];
    // The values of the last run on the wires that the node gives.
    if let Some(overlay) = overlay {
        let given: Vec<Field> = drawing
            .groups
            .iter()
            .enumerate()
            .filter_map(|(group, found)| Some((group, found.wire.as_ref()?)))
            .filter(|(_, wire)| wire.from_node.as_deref() == Some(placed.key.as_str()))
            .filter_map(|(group, wire)| Some(Field::new(wire.value.clone(), overlay.wires.get(&group)?.title.clone())))
            .collect();
        if !given.is_empty() {
            sections.push(Section::titled(LAST_RUN, given));
        }
    }
    sections.push(Section::titled(PLACEMENT, placement(&[placed], place_in_frame(drawing, placed_at))));
    // The fields of each node keep their own typed text, as those of a terminal: a dialog leaves a text in its field while an
    // agent selects another node. By its number: with its name, they would lose the keyboard to the edit that renames it.
    ui.push_id(("node", number), |ui| page.show(ui, (name, tl!("node")), &sections)).inner
}

/// The inspector of one wire, its whole value: its type, where it comes from and goes, its value of the last run, its route
/// (ide.md 4).
fn of_wire(ui: &mut egui::Ui, page: &mut Page<'_>, drawing: &Drawing, overlay: Option<&Overlay>, group: usize) -> Vec<inspector::Answer> {
    let Some(wire) = drawing.groups.get(group).and_then(|group| group.wire.as_ref()) else { return Vec::new() };
    let mut fields = Vec::new();
    if !wire.ty.is_empty() {
        fields.push(Field::code(tl!("Type"), wire.ty.as_str()));
    }
    if let Some(from) = &wire.from {
        fields.push(Field::new(tl!("From"), from.as_str()));
    }
    if !wire.to.is_empty() {
        fields.push(Field::new(tl!("To"), wire.to.join(", ")));
    }
    let mut sections = vec![Section::plain(fields)];
    if let Some(valued) = overlay.and_then(|overlay| overlay.wires.get(&group)) {
        sections.push(Section::titled(LAST_RUN, vec![Field::new(wire.value.as_str(), valued.title.as_str())]));
    }
    let route = if wire.via { Field::button(tl!("Route"), "arrange", tl!("Arrange this wire")) } else { Field::new(tl!("Route"), tl!("Automatic")) };
    sections.push(Section::titled(PLACEMENT, vec![route]));
    page.show(ui, (&wire.value, tc!("a line of the diagram", "wire")), &sections)
}

/// Where a terminal of the frame is on its edge.
#[derive(Clone, Copy)]
struct Height {
    /// From the origin of the frame (spec 11), where it is drawn.
    y: i64,
    /// By `layout`.
    fixed: bool,
}

fn height_of(drawing: &Drawing, terminal: &str) -> Option<Height> {
    let port = drawing.ports.iter().find(|port| labcraft_editor::frame_terminal(port).as_deref() == Some(terminal))?;
    Some(Height { y: labcraft_editor::frame_height(drawing, port)?, fixed: port.fixed })
}

/// The inspector of one terminal of the frame: its name, its type and its default, as its tooltip gives them, its
/// description, once `functions.list` gives the terminal (`slot`), and its `height` on its edge, which moves it
/// (`terminal.move`). `written`: its type as the file has it, none when no signature gives it, and its default.
fn of_terminal(
    ui: &mut egui::Ui,
    page: &mut Page<'_>,
    drawing: &Drawing,
    (name, number, height): (&str, u64, Option<Height>),
    slot: Option<&Slot>,
    written: (Option<&str>, String),
) -> Vec<inspector::Answer> {
    let (ty, default) = written;
    let (side, caption) = name.split_once(' ').unwrap_or(("", name));
    let mut fields = vec![Field::text(tl!("Name"), "name", caption, tl!("a name"))];
    let element = slot.and_then(|slot| element_type(&slot.ty)).is_some();
    // An input takes a value or an element of the caller (spec 10.1, #525), once its signature is known.
    if side == "input" && slot.is_some() {
        fields.push(Field::choice(tl!("Kind"), "kind", &PARAMETER_KINDS.map(text), Some(usize::from(element))));
    }
    let hint = drawing.hints.iter().find(|hint| hint.selects.as_deref() == Some(name));
    let drawn = hint.and_then(|hint| hint.text.lines().next()?.split_once(": ")).map(|(_, written)| written);
    fields.push(Field::opens(tl!("Type"), "pick type", ty.or(drawn).unwrap_or(tl!("choose"))));
    // An input of the function: its default, which an empty field removes (spec 4); an element parameter has none (14.2).
    if side == "input" && !element {
        // A default cut by the drawing is shown, not edited: the field would write it cut.
        if labcraft_editor::default_is_cut(&default) {
            fields.push(Field::new(tl!("Default"), default));
        } else {
            fields.push(Field::text(tl!("Default"), "default", default, tl!("required")).pasting(labcraft_editor::path_as_value));
        }
    }
    let mut sections = vec![Section::plain(fields)];
    if let Some(slot) = slot {
        let hint = match side {
            "input" => tl!("What this input is (Ctrl+Enter writes it)"),
            _ => tl!("What this output is (Ctrl+Enter writes it)"),
        };
        sections.push(doc_section(page.enabled, en!("Description"), ("description", &slot.doc), hint));
    }
    if let Some(Height { y, fixed }) = height {
        sections.push(Section::titled(PLACEMENT, vec![position_field(std::iter::once(fixed)), Field::integer("Y", "y", y)]));
    }
    let (remove, what) = match side {
        "input" => (tl!("Remove this input"), tl!("input of the function")),
        _ => (tl!("Remove this output"), tl!("output of the function")),
    };
    sections.push(Section::plain(vec![Field::danger("remove", remove)]));
    // The fields of each terminal keep their own typed text: a text typed for one never goes to the next selected.
    ui.push_id(("terminal", number), |ui| page.show(ui, (caption, what), &sections)).inner
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two nodes renamed at once: the one shown keeps its number under its new name, and the other is another node still.
    #[test]
    fn the_node_inspected_takes_no_name_of_another_node_renamed() {
        let mut inspected = Inspected::default();
        let shown = inspected.number_of("a");
        inspected.follow(&[("a".to_owned(), "volts".to_owned()), ("b".to_owned(), "gain".to_owned())]);
        assert_eq!(inspected.number_of("volts"), shown);
        assert_ne!(inspected.number_of("gain"), shown);
    }

    /// The field "Kind" of an input (#525), its commands written by hand from commands.md 9.4 and the decision of the owner
    /// (2026-12-05): to an element, `signature.set_type` with `element T`, and with a default, `signature.set_default`
    /// null first, in one step; back to a value, the bare type; the kind it has already, nothing.
    #[test]
    fn the_kind_of_an_input_turns_it_into_an_element_parameter_and_back() {
        let kind = |chosen: usize| inspector::Answer::Choice { key: "kind".to_owned(), chosen };
        let asked = terminal_asked(kind(1), "f.lcf", ("input stop", None), Some("bool"), false);
        let set = json!({ "file": "f.lcf", "terminal": "input stop", "type": "element bool" });
        assert_eq!(asked, Some(Asked::Command("signature.set_type".to_owned(), set)));
        let asked = terminal_asked(kind(1), "f.lcf", ("input stop", None), Some("bool"), true);
        let batch = json!({ "commands": [
            { "id": "signature.set_default", "params": { "file": "f.lcf", "terminal": "input stop", "default": null } },
            { "id": "signature.set_type", "params": { "file": "f.lcf", "terminal": "input stop", "type": "element bool" } },
        ], "label": "Make an element parameter" });
        assert_eq!(asked, Some(Asked::Command("commands.batch".to_owned(), batch)));
        let asked = terminal_asked(kind(0), "f.lcf", ("input stop", None), Some("element f64[V]"), false);
        let back = json!({ "file": "f.lcf", "terminal": "input stop", "type": "f64[V]" });
        assert_eq!(asked, Some(Asked::Command("signature.set_type".to_owned(), back)));
        assert_eq!(terminal_asked(kind(1), "f.lcf", ("input stop", None), Some("element bool"), false), None);
        assert_eq!(terminal_asked(kind(1), "f.lcf", ("input stop", None), None, false), None);
    }

    /// Two answers of one frame: a text goes after the click, since it can rename what the click names; a place typed is the
    /// one fixed, and goes with `Automatic`; nothing is written of what is removed.
    #[test]
    fn a_click_that_leaves_a_field_gives_both_commands_in_the_order_that_keeps_them() {
        use inspector::Answer;
        let (key, value) = ("name".to_owned(), "volts".to_owned());
        let named = Answer::Text { key, value };
        let place = Answer::Integer { key: "x".to_owned(), value: 7 };
        let size = Answer::Integer { key: "width".to_owned(), value: 9 };
        let position = |chosen| Answer::Choice { key: "position".to_owned(), chosen };
        let remove = Answer::Pressed { key: "remove".to_owned() };
        let turn = |answers: &[&Answer]| in_turn(answers.iter().map(|answer| (*answer).clone()).collect());
        assert_eq!(turn(&[&named, &position(1)]), [position(1), named.clone()]);
        assert_eq!(turn(&[&place, &position(1)]), std::slice::from_ref(&place));
        assert_eq!(turn(&[&position(0), &place]), [position(0)]);
        assert_eq!(turn(&[&position(0), &size]), [position(0), size]);
        assert_eq!(turn(&[&named, &remove]), [remove]);
    }

    /// The field "Position" of a terminal (ide.md 4): `Fixed` is `terminal.move` to where it is drawn, `Automatic`
    /// `layout.arrange` of it alone. Things that differ show neither.
    #[test]
    fn the_position_of_a_terminal_is_fixed_where_it_is_drawn_or_given_back() {
        let position = |chosen: usize| inspector::Answer::Choice { key: "position".to_owned(), chosen };
        let asked = |chosen, height| terminal_asked(position(chosen), "f.lcf", ("input x", height), None, false);
        let fixed = json!({ "file": "f.lcf", "terminal": "input x", "y": 56 });
        assert_eq!(asked(1, Some(56)), Some(Asked::Command("terminal.move".to_owned(), fixed)));
        assert_eq!(asked(1, None), None);
        let free = json!({ "file": "f.lcf", "terminals": ["input x"] });
        assert_eq!(asked(0, Some(56)), Some(Asked::Command("layout.arrange".to_owned(), free)));
        for (fixed, shown) in [(vec![true, true], Some(1)), (vec![false], Some(0)), (vec![true, false], None), (vec![false, true], None)] {
            assert_eq!(position_field(fixed.into_iter()).shows, Field::choice("Position", "position", &["Automatic", "Fixed"], shown).shows);
        }
    }
}
