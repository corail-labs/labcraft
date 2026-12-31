//! The front panel of a function as the view `Panel` shows it (ide.md 3): its elements, each with its kind, its direction,
//! its arguments, its place (spec 11.5) and the variants of a `dropdown`. The crate `panel` draws them; a session puts them
//! in [`crate::Drawing::panel`] for a window that shows the view.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use labcraft_check::{Checked, CheckedFile, read_escapes};
use labcraft_graph::{Arg, Function, LayoutKind, Operand, PanelDirection, PanelItem, Pattern, Point, Rhs, StatementKind};
use labcraft_types::panel::{self, Entry, Kind, Rect, Role, Size, Widget};
use labcraft_types::{Interner, MAX_TEXT, Name, Ty, TyId};
use serde_json::Value;

use crate::graph::{coordinate, definition, function_of};

/// An element of the panel, as a host gives it to the crate `panel`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Element {
    pub name: String,
    pub kind: String,
    /// A control; an indicator otherwise.
    pub control: bool,
    /// The arguments written, each as text: a text (`label:`) without its quotes, a word (`mode:`) or a constant as
    /// written.
    pub arguments: Vec<(String, String)>,
    /// Where it is on the panel and at what size: its entry of `layout`, or its automatic place (`types::panel::places`).
    pub place: Rect,
    /// Fixed: it has an `element` entry with an `at` in `layout` (spec 11.5), so the place is the one written; free
    /// otherwise, and its place is the automatic one.
    pub fixed: bool,
    /// Its value, in the JSON of commands.md 5: of the run when there is one, otherwise its starting value (ide.md 3); none
    /// when the host has none to give, as [`own_panel`] has none. For a `chart`, its history: an array of the values set,
    /// oldest first.
    #[cfg_attr(feature = "serde", serde(with = "crate::shape::serial::json_text"))]
    pub value: Option<Value>,
    /// The text of its value as the runtime writes it with its `format:` (spec 10, 5.4): the text a `numeric` shows, and
    /// whose last digit its arrows step; none without a `format:`, or one that cannot write the value.
    pub text: Option<String>,
    /// The unit a `numeric` shows its value in, which a number typed alone takes (ide.md 3): the one its `format:` names, else
    /// that of its type, a `duration` in seconds; none for a type without a unit and for another kind. Known
    /// with or without a value.
    pub unit: Option<String>,
    /// The variants of the enumeration of a `dropdown`, in the order of its type, each as commands.md 5 writes it
    /// (`"Mode.Fast"`); empty for another kind. Shared by the dropdowns of one type: a panel of many on an enumeration of
    /// many variants holds them once.
    pub variants: Arc<[String]>,
    /// The kinds of the table of spec 10 that show its type, in the order of the table, whatever their direction
    /// (`Kind::shows_type`): every kind when its type is not known (`LC5010`) or when only its kind gives it (spec 10,
    /// rule 2), so the inspector offers the kinds that `panel.set_kind` takes. Shared by the elements of one type. Only [`own_panel`] fills it: another host leaves it empty.
    pub kinds: Arc<[String]>,
    /// Its type, as the signature of the function writes it; none when nothing gives it one (`LC5010`).
    pub ty: Option<Arc<str>>,
    /// It shows a terminal of its function (spec 10): a control the input of its name, an indicator the output. Live otherwise.
    pub shows: bool,
    /// An arm of an `events` of the function names it (spec 6.5).
    pub heard: bool,
}

// A JSON value holds no NaN, so it equals itself.
impl Eq for Element {}

impl Element {
    pub fn argument(&self, name: &str) -> Option<&str> {
        self.arguments.iter().find(|(written, _)| written == name).map(|(_, value)| value.as_str())
    }

    /// The text shown with the element: its `label:`, or its name (spec 10).
    pub fn label(&self) -> &str {
        self.argument("label").unwrap_or(&self.name)
    }

    /// The role of its widget in the AccessKit tree, from the table of the kinds; a kind that the table does not hold, or
    /// in a direction it does not take, is a label.
    pub fn role(&self) -> Role {
        self.kind().and_then(|kind| if self.control { kind.control } else { kind.indicator }).unwrap_or(Role::Label)
    }

    /// The widget that draws it, from the table of the kinds; none for a kind that the table does not hold.
    pub fn widget(&self) -> Option<Widget> {
        self.kind().map(|kind| kind.widget)
    }

    /// Its kind in the table of the kinds; none for a kind that the table does not hold.
    pub fn kind(&self) -> Option<&'static Kind> {
        panel::kind(&self.kind)
    }
}

/// The elements of the panel of the function of `checked.files[file]`, in the order of its `panel` section, each at its
/// place: empty for a function without one. No value: those of a run come from the run.
pub fn own_panel(checked: &Checked, file: usize, names: &Interner) -> Vec<Element> {
    let Some(file) = checked.files.get(file) else { return Vec::new() };
    let Some(section) = &file.file.panel else { return Vec::new() };
    // The first entry of each element counts (`LC5007`).
    let mut written: HashMap<Name, (&Point, &Option<Point>)> = HashMap::new();
    for item in file.file.layout.iter().flat_map(|layout| &layout.items) {
        if let LayoutKind::Element { name, at, size } = &item.kind {
            written.entry(*name).or_insert((at, size));
        }
    }
    let entries: Vec<Entry<'_>> = section
        .items
        .iter()
        .map(|item| {
            let (at, size) = written.get(&item.name).map_or((None, None), |(at, size)| entry(at, size, names));
            Entry { kind: names.resolve(item.kind), at, size }
        })
        .collect();
    let mut shared: HashMap<TyId, Arc<[String]>> = HashMap::new();
    let mut shown: HashMap<TyId, Arc<[String]>> = HashMap::new();
    let function = function_of(file);
    let inputs: HashSet<Name> = function.iter().flat_map(|function| &function.signature.params).map(|param| param.name).collect();
    let outputs: HashSet<Name> = function.iter().flat_map(|function| &function.signature.outputs).map(|output| output.name).collect();
    let heard = function.map(sources).unwrap_or_default();
    let viewer = checked.libraries.get(file.library as usize).map(|library| library.id);
    let mut texts: HashMap<TyId, Option<Arc<str>>> = HashMap::new();
    section
        .items
        .iter()
        .zip(panel::places(&entries).into_iter().zip(&entries))
        .map(|(item, (place, entry))| {
            let kind = names.resolve(item.kind).to_owned();
            let control = item.direction == PanelDirection::Control;
            let ty = file.resolved.ty(item.id);
            let text = texts.entry(ty).or_insert_with(|| {
                let viewer = viewer.filter(|_| !checked.types.has_error(ty))?;
                Some(checked.types.display(ty, viewer, names).into())
            });
            let text = text.clone();
            let unit = shown_unit(checked, file, item, ty, names);
            let variants = if kind == "dropdown" {
                shared.entry(ty).or_insert_with(|| variants(checked, file, ty, names).into()).clone()
            } else {
                Arc::from([])
            };
            // An element whose type only its kind gives (spec 10, rule 2) takes another kind as well: every kind is offered,
            // as for a type not known, and `panel.set_kind` judges what its wires allow (decision of the owner, 2026-12-05).
            let in_signature = inputs.contains(&item.name) || outputs.contains(&item.name);
            let from_kind = !in_signature && panel::kind(&kind).is_some_and(|kind| kind.one_type().is_some());
            let ty = if from_kind { TyId::ERROR } else { ty };
            let kinds = shown.entry(ty).or_insert_with(|| kinds_showing(checked, ty).into()).clone();
            Element {
                name: names.resolve(item.name).to_owned(),
                kind,
                control,
                arguments: item.args.iter().flatten().filter_map(|arg| argument(arg, names)).collect(),
                place,
                fixed: entry.at.is_some(),
                value: None,
                text: None,
                unit,
                variants,
                kinds,
                ty: text,
                shows: if control { inputs.contains(&item.name) } else { outputs.contains(&item.name) },
                heard: heard.contains(&item.name),
            }
        })
        .collect()
}

/// The sources of the arms of every `events` of the function, by their names (spec 6.5): an element before a value (R-23).
fn sources(function: &Function) -> HashSet<Name> {
    let mut found = HashSet::new();
    let mut bodies = vec![&function.body];
    while let Some(body) = bodies.pop() {
        for statement in &body.statements {
            let StatementKind::Binding { value, .. } = &statement.kind else { continue };
            match value {
                Rhs::For(each) => bodies.push(&each.body),
                Rhs::Loop(repeat) => bodies.push(&repeat.body),
                _ => {}
            }
            for arm in value.arms() {
                if let Pattern::Source { source, .. } = &arm.pattern {
                    found.insert(source.first);
                }
                bodies.push(&arm.body);
            }
        }
    }
    found
}

/// An input of the function, for the control of its name, whose field `default` is the default of the input (spec 10, ide.md
/// 3).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Input {
    pub name: String,
    /// Its default as the file writes it, cut with `…` past a length that no field edits; none when it has none.
    pub default: Option<String>,
}

/// The inputs of the function of `checked.files[file]`, its element parameters left out, in the order of its signature, from
/// the file as it was checked: the function need not draw.
pub fn own_inputs(checked: &Checked, file: usize, names: &Interner) -> Vec<Input> {
    let Some(function) = checked.files.get(file).and_then(function_of) else { return Vec::new() };
    function
        .signature
        .params
        .iter()
        .filter(|param| !param.element)
        .map(|param| Input {
            name: names.resolve(param.name).to_owned(),
            default: param.default.as_ref().map(|default| labcraft_format::write_constant(default, names, crate::graph::CONSTANT_BYTES)),
        })
        .collect()
}

/// The unit a `numeric` shows its value in (spec 10; ide.md 3): the one its `format:` names, as `check` reads the format, else
/// that of its type, as the runtime writes it (`Ty::unit`, `Unit::text`), a `duration` in seconds; none for a type without a
/// unit, and for another kind.
fn shown_unit(checked: &Checked, file: &CheckedFile, item: &PanelItem, ty: TyId, names: &Interner) -> Option<String> {
    if !panel::kind(names.resolve(item.kind)).is_some_and(|kind| kind.widget == Widget::Numeric) {
        return None;
    }
    labcraft_check::format_unit_of(item, &file.resolved, names)
        .or_else(|| checked.types.get(definition(&checked.types, &checked.libraries, ty)).unit()?.text())
}

/// The kinds of the table that show `ty`, in its order (`Kind::shows_type`).
fn kinds_showing(checked: &Checked, ty: TyId) -> Vec<String> {
    let mut follow = |ty: TyId| definition(&checked.types, &checked.libraries, ty);
    panel::kinds().filter(|kind| kind.shows_type(&checked.types, ty, &mut follow)).map(|kind| kind.name.to_owned()).collect()
}

/// The place and the size that an `element` entry writes (spec 11.5): a coordinate that `check` refuses (`LC5005`) places
/// nothing, and a size that it refuses is none.
fn entry(at: &Point, size: &Option<Point>, names: &Interner) -> (Option<(i64, i64)>, Option<Size>) {
    let size = size.and_then(|size| point(&size, names)).filter(|(width, height)| *width > 0 && *height > 0);
    (point(at, names), size.map(|(width, height)| Size { width, height }))
}

fn point(point: &Point, names: &Interner) -> Option<(i64, i64)> {
    Some((coordinate(point.x, names)?, coordinate(point.y, names)?))
}

/// An argument as the crate `panel` reads it: a text without its quotes, anything else as written.
fn argument(arg: &Arg, names: &Interner) -> Option<(String, String)> {
    let Arg::Value { name: Some(name), value, .. } = arg else { return None };
    let text = match value {
        Operand::Text(_, text) => read_escapes(text).into_owned(),
        other => labcraft_format::write_operand(other, names, MAX_TEXT),
    };
    Some((names.resolve(*name).to_owned(), text))
}

/// The variants of the enumeration that `ty` is, as commands.md 5 writes them, in the order of the type; none for another type.
fn variants(checked: &Checked, file: &CheckedFile, ty: TyId, names: &Interner) -> Vec<String> {
    let Some(viewer) = checked.libraries.get(file.library as usize).map(|library| library.id) else { return Vec::new() };
    match checked.types.get(definition(&checked.types, &checked.libraries, ty)) {
        Ty::Enum(variants) => variants.iter().map(|variant| checked.types.variant_text(ty, variant.name, viewer, names)).collect(),
        _ => Vec::new(),
    }
}
