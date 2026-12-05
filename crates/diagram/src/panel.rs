//! The front panel of a function as the view `Panel` shows it (ide.md 3): its elements, each with its kind, its direction,
//! its arguments, its place (spec 11.5) and the variants of a `dropdown`. The crate `panel` draws them; a session puts them
//! in [`crate::Drawing::panel`] for a window that shows the view.

use std::collections::HashMap;
use std::sync::Arc;

use labcraft_check::{Checked, CheckedFile, read_escapes};
use labcraft_graph::{Arg, LayoutKind, Operand, PanelDirection, Point};
use labcraft_types::panel::{self, Entry, Kind, Rect, Role, Size, Widget};
use labcraft_types::{Interner, MAX_TEXT, Name, Ty, TyId};
use serde_json::Value;

use crate::graph::{coordinate, definition};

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
    /// The variants of the enumeration of a `dropdown`, in the order of its type, each as commands.md 5 writes it
    /// (`"Mode.Fast"`); empty for another kind. Shared by the dropdowns of one type: a panel of many on an enumeration of
    /// many variants holds them once.
    pub variants: Arc<[String]>,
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
    section
        .items
        .iter()
        .zip(panel::places(&entries).into_iter().zip(&entries))
        .map(|(item, (place, entry))| {
            let kind = names.resolve(item.kind).to_owned();
            let variants = if kind == "dropdown" {
                let ty = file.resolved.ty(item.id);
                shared.entry(ty).or_insert_with(|| variants(checked, file, ty, names).into()).clone()
            } else {
                Arc::from([])
            };
            Element {
                name: names.resolve(item.name).to_owned(),
                kind,
                control: item.direction == PanelDirection::Control,
                arguments: item.args.iter().flatten().filter_map(|arg| argument(arg, names)).collect(),
                place,
                fixed: entry.at.is_some(),
                value: None,
                text: None,
                variants,
            }
        })
        .collect()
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
