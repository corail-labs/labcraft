//! `panel.add`, `panel.delete`, `panel.move`, `panel.free`, `panel.resize`, `panel.rename`, `panel.set_kind` and
//! `panel.set_argument` (commands.md 6.7): the items of the `panel` section (spec 10) and their `element` entries of
//! `layout` (spec 11.5), on the model of `block.*`. A place and a size go on the grid of 8; an element without an entry is
//! where the automatic placement of 11.5 puts it, which `labcraft_types::panel::places` gives, as every reader places it.
//! Canonical form orders the items and the entries, and removes a section left empty (spec 5.2).

use std::collections::{BTreeSet, HashMap, HashSet};

use labcraft_format::read;
use labcraft_graph::{Arg, Attached, Layout, LayoutItem, LayoutKind, Operand, Panel, PanelDirection, PanelItem, StatementKind};
use labcraft_types::panel::{self as kinds, Entry, OTHER_LEAST, Size};
use labcraft_types::{Code, Name};

use crate::add::{coordinate, in_range};
use crate::layout::{on_grid, value_of};
use crate::model::Edit;
use crate::refs::nearest;
use crate::{EditError, Edited, Judge, Lookup, Point, Terminal, cut, names, scope};

fn items(edit: &Edit) -> &[PanelItem] {
    edit.file.panel.as_ref().map(|panel| panel.items.as_slice()).unwrap_or_default()
}

/// The index and the name of the item of the element `element`, or `edit.unknown` with the nearest names.
fn find(edit: &Edit, element: &str, parameter: &'static str) -> Result<(usize, Name), EditError> {
    let name = edit.names.find(element);
    if let Some(found) = items(edit).iter().position(|item| Some(item.name) == name).zip(name) {
        return Ok(found);
    }
    let known: Vec<String> = items(edit).iter().map(|item| edit.text(item.name).to_owned()).collect();
    Err(EditError::new("edit.unknown", format!("no element of the panel is named `{}`", cut(element)))
        .of(parameter)
        .expecting(nearest(element, &known)))
}

/// Whether `element` names an element of the panel (`view.select`): else `edit.unknown`, with the nearest names, on `elements`.
pub(crate) fn exists(edit: &Edit, element: &str) -> Result<(), EditError> {
    find(edit, element, "elements").map(|_| ())
}

/// The items that `elements` names, each once, in the order given.
fn find_all(edit: &Edit, elements: &[String], parameter: &'static str) -> Result<Vec<(usize, Name)>, EditError> {
    let mut seen = HashSet::new();
    let mut found = Vec::with_capacity(elements.len());
    for element in elements {
        let item = find(edit, element, parameter)?;
        if seen.insert(item.1) {
            found.push(item);
        }
    }
    if found.is_empty() {
        return Err(EditError::invalid(parameter, format!("`{parameter}` names at least one element")));
    }
    Ok(found)
}

fn item_mut(edit: &mut Edit, index: usize) -> Result<&mut PanelItem, EditError> {
    edit.file.panel.as_mut().and_then(|panel| panel.items.get_mut(index)).ok_or_else(|| EditError::internal("an element that went"))
}

/// `name.taken` of `name` when an element of the panel has it.
fn free(edit: &Edit, name: &str) -> Result<(), EditError> {
    if items(edit).iter().any(|item| edit.text(item.name) == name) {
        return Err(EditError::new("name.taken", format!("`{}` is already an element of the panel", cut(name))).of("name"));
    }
    // An element source is the element whatever value bears its name (spec 6.5, R-23): the arm of a notifier `n` would hear an
    // element named `n`.
    if let Ok(function) = edit.body_function()
        && scope::all(function).iter().any(|loc| {
            let Some(StatementKind::Binding { value: labcraft_graph::Rhs::Events(events), .. }) =
                scope::statement(function, loc).map(|found| &found.kind)
            else {
                return false;
            };
            events.arms.iter().any(
            |arm| matches!(&arm.pattern, labcraft_graph::Pattern::Source { source, .. } if edit.text(source.first) == name && source.rest.is_empty()),
        )
        })
    {
        return Err(
            EditError::new("name.taken", format!("`{}` is the source of an arm of an `events`, which would hear the element", cut(name))).of("name")
        );
    }
    Ok(())
}

/// The place and the size of each element that an `element` entry places, its first entry (`LC5007`: the first counts, as
/// for the drawing).
fn entries(edit: &Edit) -> HashMap<Name, ((i64, i64), Option<Size>)> {
    let mut found = HashMap::new();
    for item in edit.file.layout.iter().flat_map(|layout| &layout.items) {
        let LayoutKind::Element { name, at, size } = &item.kind else { continue };
        if found.contains_key(name) {
            continue;
        }
        let (Some(x), Some(y)) = (value_of(edit, &at.x), value_of(edit, &at.y)) else { continue };
        let size = size.as_ref().and_then(|size| Some(Size { width: value_of(edit, &size.x)?, height: value_of(edit, &size.y)? }));
        found.insert(*name, ((x, y), size));
    }
    found
}

/// Where each element is, in the order of the `panel` section (spec 11.5): its top-left corner.
fn places(edit: &Edit, entries: &HashMap<Name, ((i64, i64), Option<Size>)>) -> Vec<(i64, i64)> {
    let placed: Vec<Entry<'_>> = items(edit)
        .iter()
        .map(|item| {
            let found = entries.get(&item.name);
            Entry { kind: edit.text(item.kind), at: found.map(|(at, _)| *at), size: found.and_then(|(_, size)| *size) }
        })
        .collect();
    kinds::places(&placed).into_iter().map(|rect| (rect.x, rect.y)).collect()
}

/// Writes the `element` entry of `name`: its first entry changed, or a new one.
fn write_entry(edit: &mut Edit, name: Name, at: (i64, i64), size: Option<Size>) {
    let point = |edit: &mut Edit, x: i64, y: i64| labcraft_graph::Point { id: edit.id(), x: coordinate(edit, x), y: coordinate(edit, y) };
    let at = point(edit, at.0, at.1);
    let size = size.map(|size| point(edit, size.width, size.height));
    let kind = LayoutKind::Element { name, at, size };
    let (id, layout_id) = (edit.id(), edit.id());
    let layout = edit.file.layout.get_or_insert_with(|| Layout { id: layout_id, comments: Attached::default(), items: Vec::new(), end: Vec::new() });
    match layout.items.iter_mut().find(|item| matches!(&item.kind, LayoutKind::Element { name: entry, .. } if *entry == name)) {
        Some(found) => found.kind = kind,
        None => layout.items.push(LayoutItem { id, comments: Attached::default(), kind }),
    }
}

/// Removes every `element` entry of these names.
fn remove_entries(edit: &mut Edit, names: &HashSet<Name>) {
    if let Some(layout) = &mut edit.file.layout {
        layout.items.retain(|item| !matches!(&item.kind, LayoutKind::Element { name, .. } if names.contains(name)));
    }
}

/// The kind of the table that `kind` names, or `params.invalid` with the kinds of spec 10.
fn kind_of(kind: &str) -> Result<&'static kinds::Kind, EditError> {
    kinds::kind(kind).ok_or_else(|| {
        let known: Vec<&str> = kinds::names().collect();
        EditError::invalid("kind", format!("`{}` is no kind of the panel: {}", cut(kind), known.join(", ")))
    })
}

/// `LC5020` as a refusal: a kind in a direction that it does not take.
fn takes(kind: &kinds::Kind, control: bool, parameter: &'static str) -> Result<(), EditError> {
    if kind.takes_direction(control) {
        return Ok(());
    }
    Err(EditError::invalid(parameter, format!("a `{}` is no {} (LC5020)", kind.name, if control { "control" } else { "indicator" })))
}

/// A point of `layout` on the grid of 8, within the bounds of a coordinate.
fn on_the_grid(at: Point, parameter: &'static str) -> Result<(i64, i64), EditError> {
    in_range(at, parameter)?;
    Ok((on_grid(at.x), on_grid(at.y)))
}

/// `panel.add`: the item `direction name: kind`, which canonical form puts in its place (spec 5.2), fixed at `at` when it
/// is given. The name is the kind when it is free among the elements, the inputs and the outputs, else the kind
/// numbered: `numeric_2`.
pub(crate) fn add(
    edit: &mut Edit,
    judge: &dyn Judge,
    kind: &str,
    control: bool,
    name: Option<&str>,
    at: Option<Point>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    let given = name.is_some();
    let found = kind_of(kind)?;
    takes(found, control, "direction")?;
    let name = match name {
        Some(name) => {
            names::valid(name, "name")?;
            free(edit, name)?;
            name.to_owned()
        }
        None => {
            let function = edit.body_function()?;
            let terminals =
                function.signature.params.iter().map(|param| param.name).chain(function.signature.outputs.iter().map(|output| output.name));
            let taken: BTreeSet<&str> = items(edit).iter().map(|item| item.name).chain(terminals).map(|name| edit.text(name)).collect();
            numbered(found.name, &taken)
        }
    };
    let at = at.map(|at| on_the_grid(at, "at")).transpose()?;
    let item = PanelItem {
        id: edit.id(),
        comments: Attached::default(),
        direction: if control { PanelDirection::Control } else { PanelDirection::Indicator },
        name: edit.intern(&name),
        kind: edit.intern(found.name),
        args: None,
    };
    let interned = item.name;
    let panel_id = edit.id();
    edit.file.panel.get_or_insert_with(|| Panel { id: panel_id, comments: Attached::default(), items: Vec::new(), end: Vec::new() }).items.push(item);
    if let Some(at) = at {
        write_entry(edit, interned, at, None);
    }
    edited.names.insert("element", name);
    // A name given can be that of a terminal or of an element parameter; the names it numbers cannot.
    if given { refuse_rebinding(edit, judge) } else { Ok(()) }
}

/// `base` when it is free, else `base_2`, `base_3`… (commands.md 6.7, `panel.add`): not `names::fresh`, which writes
/// `base2`.
fn numbered(base: &str, taken: &BTreeSet<&str>) -> String {
    let mut name = base.to_owned();
    let mut n = 1_u64;
    while taken.contains(name.as_str()) {
        n += 1;
        name = format!("{base}_{n}");
    }
    name
}

/// `panel.delete`: the items and their entries. What names them in the diagram stays, and `check` says so (`LC2010`).
pub(crate) fn delete(edit: &mut Edit, elements: &[String]) -> Result<(), EditError> {
    let gone: HashSet<Name> = find_all(edit, elements, "elements")?.into_iter().map(|(_, name)| name).collect();
    if let Some(panel) = &mut edit.file.panel {
        panel.items.retain(|item| !gone.contains(&item.name));
    }
    remove_entries(edit, &gone);
    Ok(())
}

/// `panel.free`: their entries go, and the elements are placed automatically again.
pub(crate) fn free_elements(edit: &mut Edit, elements: &[String]) -> Result<(), EditError> {
    let names: HashSet<Name> = find_all(edit, elements, "elements")?.into_iter().map(|(_, name)| name).collect();
    remove_entries(edit, &names);
    Ok(())
}

/// `panel.move`: the first element by about `by`, to the nearest point of the grid, and the others as far, each fixed with
/// its size kept, as `node.move` moves nodes. A move that comes to nothing fixes the free elements where they are, which
/// the editor asks before a gesture that would make them jump (spec 11.5), and leaves the fixed ones as they are.
pub(crate) fn move_elements(edit: &mut Edit, elements: &[String], by: Point) -> Result<(), EditError> {
    let found = find_all(edit, elements, "elements")?;
    let entries = entries(edit);
    let places = places(edit, &entries);
    let from: Vec<(i64, i64)> = found.iter().map(|(index, _)| places.get(*index).copied().unwrap_or_default()).collect();
    let (x, y) = from.first().copied().unwrap_or_default();
    // Along an axis moved by nothing, nothing lands: by `[0, 0]` each element stays exactly where it is, a free one gets
    // its entry there.
    let land = |at: i64, by: i64| if by == 0 { 0 } else { on_grid(at.saturating_add(by)).saturating_sub(at) };
    let landed = (land(x, by.x), land(y, by.y));
    for ((_, name), (x, y)) in found.into_iter().zip(from) {
        if landed == (0, 0) && entries.contains_key(&name) {
            continue;
        }
        let to = Point { x: x.saturating_add(landed.0), y: y.saturating_add(landed.1) };
        in_range(to, "by")?;
        let size = entries.get(&name).and_then(|(_, size)| *size);
        write_entry(edit, name, (to.x, to.y), size);
    }
    Ok(())
}

/// `panel.resize`: the `size` of its entry, on the grid and at least the least size of its kind; `None` removes it. A free
/// element gets its entry at its automatic place.
pub(crate) fn resize(edit: &mut Edit, element: &str, size: Option<Point>) -> Result<(), EditError> {
    let (index, name) = find(edit, element, "element")?;
    let least = items(edit).get(index).and_then(|item| kinds::kind(edit.text(item.kind))).map_or(OTHER_LEAST, |kind| kind.least);
    let entries = entries(edit);
    let at = match entries.get(&name) {
        Some((at, _)) => *at,
        // A free element that keeps its size keeps no entry.
        None if size.is_none() => return Ok(()),
        None => places(edit, &entries).get(index).copied().unwrap_or_default(),
    };
    let size = size
        .map(|size| on_the_grid(size, "size").map(|(width, height)| Size { width: width.max(least.width), height: height.max(least.height) }))
        .transpose()?;
    write_entry(edit, name, at, size);
    Ok(())
}

/// The terminal of the function that the element `name` shows (spec 10, rule 1): the input of its name for a `control`,
/// the output for an `indicator`. None for an element that exists only live, or no element.
fn shows(edit: &Edit, name: Name) -> Option<Terminal> {
    let item = items(edit).iter().find(|item| item.name == name)?;
    let signature = &edit.function()?.signature;
    let text = edit.text(name).to_owned();
    match item.direction {
        PanelDirection::Control => signature.params.iter().any(|param| param.name == name).then_some(Terminal::Input(text)),
        PanelDirection::Indicator => signature.outputs.iter().any(|output| output.name == name).then_some(Terminal::Output(text)),
    }
}

/// The terminal that the element `element` shows, which `panel.rename` renames with it.
pub(crate) fn terminal_of(edit: &Edit, element: &str) -> Result<Option<Terminal>, EditError> {
    let (_, name) = find(edit, element, "element")?;
    Ok(shows(edit, name))
}

/// `panel.rename` of an element that exists only live: its item, its entries, and in the function the `ui.get` and `ui.set`
/// nodes and the arguments of element parameters that name it. An element that shows an input or an output is renamed with
/// it, by `signature.rename` (`rename_with_terminal`).
pub(crate) fn rename(edit: &mut Edit, judge: &dyn Judge, element: &str, new: &str, edited: &mut Edited) -> Result<(), EditError> {
    let (_, from) = find(edit, element, "element")?;
    edited.names.insert("element", new.to_owned());
    if edit.text(from) == new {
        return Ok(());
    }
    names::valid(new, "name")?;
    rename_element(edit, judge, from, new)?;
    refuse_rebinding(edit, judge)
}

/// The element of the name of a terminal renamed, when it shows that terminal, follows it (`signature.rename`): spec 10,
/// rule 1.
pub(crate) fn rename_with_terminal(edit: &mut Edit, judge: &dyn Judge, terminal: &Terminal, new: &str) -> Result<(), EditError> {
    let Some(from) = edit.names.find(terminal.name()) else { return Ok(()) };
    if terminal.name() == new || shows(edit, from).as_ref() != Some(terminal) {
        return Ok(());
    }
    rename_element(edit, judge, from, new)
}

fn rename_element(edit: &mut Edit, judge: &dyn Judge, from: Name, new: &str) -> Result<(), EditError> {
    free(edit, new)?;
    let to = edit.intern(new);
    if let Some(panel) = &mut edit.file.panel {
        for item in panel.items.iter_mut().filter(|item| item.name == from) {
            item.name = to;
        }
    }
    if let Some(layout) = &mut edit.file.layout {
        for item in &mut layout.items {
            if let LayoutKind::Element { name, .. } = &mut item.kind
                && *name == from
            {
                *name = to;
            }
        }
    }
    rename_in_body(edit, judge, from, to)
}

fn arg_name(edit: &Edit, arg: &Arg) -> Option<String> {
    match arg {
        Arg::Value { name: Some(name), .. } => Some(edit.text(*name).to_owned()),
        _ => None,
    }
}

/// The first argument of each `ui.get` and `ui.set`, the argument of each element parameter, and the source of each arm of an
/// `events`, that name `from`: an element source is the element whatever value bears its name (spec 6.5, R-23).
fn rename_in_body(edit: &mut Edit, judge: &dyn Judge, from: Name, to: Name) -> Result<(), EditError> {
    let names_from = |arg: &Arg| matches!(arg, Arg::Value { value: Operand::Path(path), .. } if path.first == from && path.rest.is_empty());
    // The element parameters of each callee, by their place among the inputs and their name: one lookup per callee.
    let mut known: HashMap<String, Vec<(usize, String)>> = HashMap::new();
    // Where each argument to rename is: the statement, and the place of the argument in its call.
    let mut found: Vec<(scope::Loc, usize)> = Vec::new();
    let function = edit.body_function()?;
    for loc in scope::all(function) {
        let Some(statement) = scope::statement(function, &loc) else { continue };
        let (StatementKind::Call(call) | StatementKind::Binding { value: labcraft_graph::Rhs::Call(call), .. }) = &statement.kind else { continue };
        if !call.args.iter().any(names_from) {
            continue;
        }
        let callee = crate::wire::edit_node_text(edit, call);
        let elements = known.entry(callee).or_insert_with_key(|callee| match judge.callable(&edit.path, callee) {
            Lookup::Found(callable) => {
                callable.inputs.iter().enumerate().filter(|(_, input)| input.element).map(|(at, input)| (at, input.name.clone())).collect()
            }
            Lookup::Unknown(_) => Vec::new(),
        });
        let mut positional = 0;
        for (at, arg) in call.args.iter().enumerate() {
            let named = arg_name(edit, arg);
            let an_element = match &named {
                Some(named) => elements.iter().any(|(_, input)| input == named),
                None => elements.iter().any(|(place, _)| *place == positional),
            };
            if named.is_none() {
                positional += 1;
            }
            if an_element && names_from(arg) {
                found.push((loc.clone(), at));
            }
        }
    }
    let function = edit.body_function_mut()?;
    for loc in scope::all(function) {
        let Some(statement) = scope::statement_mut(function, &loc) else { continue };
        let StatementKind::Binding { value: labcraft_graph::Rhs::Events(events), .. } = &mut statement.kind else { continue };
        for arm in &mut events.arms {
            if let labcraft_graph::Pattern::Source { source, .. } = &mut arm.pattern
                && source.first == from
                && source.rest.is_empty()
            {
                source.first = to;
            }
        }
    }
    for (loc, at) in found {
        let Some(Arg::Value { value: Operand::Path(path), .. }) =
            scope::statement_mut(function, &loc).and_then(crate::places::args_mut).and_then(|args| args.get_mut(at))
        else {
            continue;
        };
        path.first = to;
    }
    Ok(())
}

/// `panel.set_kind`: the kind and the direction of the element, with the arguments that the new kind takes. What `check`
/// would then find wrong with the element (`LC5011`, `LC5020`, `LC5002`; a `default:` or a `ui.set` of a type the new kind
/// does not show, `LC3017`, `LC3001`) is `params.invalid`.
pub(crate) fn set_kind(edit: &mut Edit, judge: &dyn Judge, element: &str, kind: &str, control: Option<bool>) -> Result<(), EditError> {
    let (index, _) = find(edit, element, "element")?;
    let found = kind_of(kind)?;
    let was_control = items(edit).get(index).is_some_and(|item| item.direction == PanelDirection::Control);
    takes(found, control.unwrap_or(was_control), if control.is_some() { "direction" } else { "kind" })?;
    let kind_name = edit.intern(found.name);
    let args = item_mut(edit, index)?.args.take().map(Vec::from).unwrap_or_default();
    let args: Vec<Arg> = args.into_iter().filter(|arg| arg_name(edit, arg).is_some_and(|name| found.argument(&name).is_some())).collect();
    let item = item_mut(edit, index)?;
    item.kind = kind_name;
    item.direction = if control.unwrap_or(was_control) { PanelDirection::Control } else { PanelDirection::Indicator };
    item.args = (!args.is_empty()).then(|| args.into_boxed_slice());
    refuse_new(edit, judge, &[Code::Lc5011, Code::Lc5020, Code::Lc5002, Code::Lc3017, Code::Lc3001], "kind")
}

/// `panel.set_argument`: `argument: value` in the item, in its place or last; `None` removes it. `value` is a constant as
/// an argument holds it (spec 10). A mistake that changes what the program reads (`LC3017`, `LC5012`, `LC5022`) is
/// `params.invalid`; an argument of how the element looks is written as given, and `check` judges it (`LC5021`).
pub(crate) fn set_argument(
    edit: &mut Edit,
    judge: &dyn Judge,
    element: &str,
    argument: &str,
    value: Option<&str>,
    edited: &mut Edited,
) -> Result<(), EditError> {
    let (index, _) = find(edit, element, "element")?;
    names::valid(argument, "argument").map_err(|_| EditError::invalid("argument", format!("`{}` is no name of an argument", cut(argument))))?;
    let name = edit.intern(argument);
    let operand = value.map(|value| read_argument(edit, value)).transpose()?;
    // A constant that names a library that the file does not import adds its `use` (commands.md 9.2).
    if let Some(operand) = &operand {
        crate::imports::import_operand(edit, judge, operand, None, edited)?;
    }
    let item = item_mut(edit, index)?;
    let mut args: Vec<Arg> = item.args.take().map(Vec::from).unwrap_or_default();
    let at = args.iter().position(|arg| matches!(arg, Arg::Value { name: Some(found), .. } if *found == name));
    if let Some(at) = at {
        args.remove(at);
    }
    if let Some(operand) = operand {
        args.insert(at.unwrap_or(args.len()), Arg::Value { id: operand.id(), name: Some(name), value: operand });
    }
    item.args = (!args.is_empty()).then(|| args.into_boxed_slice());
    refuse_new(edit, judge, &[Code::Lc3017, Code::Lc5012, Code::Lc5022], "value")
}

/// The value of an argument, read by the grammar of the `panel` section: a constant (a number, a text, a boolean, a
/// variant without values, an array of those) or a word (`held`).
fn read_argument(edit: &mut Edit, value: &str) -> Result<Operand, EditError> {
    let shown = cut(value);
    let text = format!("labcraft 1\n\nfn f() -> () {{\n}}\n\npanel {{\n    control x: k(a: {value})\n}}\n");
    let limits = edit.limits().clone();
    let reading = read(text.as_bytes(), &mut edit.names, &limits);
    let not_one = || EditError::invalid("value", format!("`{shown}` is not one value of an argument"));
    let Some(file) = reading.file else {
        let why = reading.report.diagnostics().first().map(|diagnostic| diagnostic.message.clone()).unwrap_or_default();
        return Err(EditError::invalid("value", format!("`{shown}` does not read: {why}")));
    };
    let Some(panel) = file.panel else { return Err(not_one()) };
    let [item] = panel.items.as_slice() else { return Err(not_one()) };
    let Some(args) = &item.args else { return Err(not_one()) };
    let [Arg::Value { value: operand, .. }] = args.as_ref() else { return Err(not_one()) };
    if matches!(operand, Operand::Hole(_)) {
        return Err(not_one());
    }
    Ok(operand.clone())
}

/// What `check` would find wrong with an element that a name gives to another: the name of an element parameter
/// (`LC5001`), of an input or an output that its direction or its kind cannot show (`LC5002`, `LC5011`), or of an input
/// while it has a `default:` (`LC5012`). `panel.add`, `panel.rename` and `signature.rename` refuse it.
pub(crate) fn refuse_rebinding(edit: &Edit, judge: &dyn Judge) -> Result<(), EditError> {
    refuse_new(edit, judge, &[Code::Lc5001, Code::Lc5002, Code::Lc5011, Code::Lc5012], "name")
}

/// An error of these codes that the text after the operation has and the text before did not is `params.invalid` of
/// `parameter`, its message with its code.
pub(crate) fn refuse_new(edit: &Edit, judge: &dyn Judge, codes: &[Code], parameter: &'static str) -> Result<(), EditError> {
    match crate::wire::new_error(edit, judge, codes)? {
        Some(diagnostic) => Err(EditError::invalid(parameter, format!("{} ({})", diagnostic.message, diagnostic.code().as_str()))),
        None => Ok(()),
    }
}
