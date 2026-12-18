//! A field of a struct (notation 2.7, "A field of a struct"; #276). A wire of a struct ended on an input that does not take
//! it offers the fields that fit: one is written at once, several open a list, none is the refusal of 2.5. The pill of a
//! field opens the list again, and "Take a field ▸" of the menu of a struct starts a wire from one of its fields. The
//! fields, where they can go and whether they fit come from the drawing (`labcraft_diagram::fields_for`), as
//! `wire.connect` judges a path (commands.md 9.11); the path is written by one `wire.connect`.

use egui::Pos2;
use labcraft_diagram::{Drawing, FieldFit, FieldOf, fields_for};

use crate::Intent;

/// `wire`, an [`Intent::Wire`] from a value, from its field `path` instead.
pub fn with_field(mut wire: Intent, path: &str) -> Intent {
    if let Intent::Wire { from, .. } = &mut wire {
        from.push('.');
        from.push_str(path);
    }
    wire
}

/// The input whose pill of a field is under `at`, in units, among those shown.
pub(crate) fn pill_under(drawing: &Drawing, at: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<usize> {
    drawing.ports.iter().position(|port| port.pill.is_some_and(|area| crate::fields::units(area).expand(1.0).contains(at)) && visible(port.within))
}

/// A click on the pill of the field that the input `port` reads (notation 2.7): the list of the fields of its value again,
/// the field it reads chosen. The wire chosen replaces it, its route kept, since its value does not change.
pub(crate) fn of_pill(drawing: &Drawing, port: usize) -> Option<Intent> {
    let input = drawing.ports.get(port).filter(|input| !input.field.is_empty() && !input.name.is_empty())?;
    let source = drawing.ports.get(crate::wiring::source_of(drawing, input)?)?;
    let offers: Vec<FieldFit> = fields_for(drawing, source, input);
    if offers.is_empty() {
        return None;
    }
    let wire = Intent::Wire {
        from: crate::wiring::start_name(drawing, source),
        to: input.name.clone(),
        arm: (!input.arm.is_empty()).then(|| input.arm.clone()),
        replace: true,
        accept_mismatch: false,
        routes: Vec::new(),
        branch: false,
        through: Vec::new(),
        open: None,
    };
    Some(Intent::ListFields { offers, wire: Box::new(wire), current: input.field.clone() })
}

/// The fields that "Take a field ▸" offers on a terminal where a value of a struct starts, with their types.
pub(crate) fn of_value(drawing: &Drawing, port: usize) -> &[FieldOf] {
    drawing
        .ports
        .get(port)
        .filter(|port| !port.input && !port.name.is_empty())
        .and_then(|port| port.ty)
        .and_then(|ty| drawing.fields.get(ty))
        .map_or(&[], Vec::as_slice)
}

/// How the menu shows a field: `.voltage  f64[V]`.
pub(crate) fn shown(field: &FieldOf, drawing: &Drawing) -> String {
    let ty = field.ty.and_then(|ty| drawing.types.get(ty)).map(String::as_str).unwrap_or_default();
    if ty.is_empty() { format!(".{}", field.path) } else { format!(".{}  {ty}", field.path) }
}
