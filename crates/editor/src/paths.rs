//! A field of a struct (notation 2.7, "A field of a struct"; #276). A wire of a struct ended on an input that does not take
//! it offers the fields that fit: one is written at once, several open a list, none is the refusal of 2.5. The pill of a
//! field opens the list again, and "Take a field ▸" of the menu of a struct starts a wire from one of its fields. The
//! fields, where they can go and whether they fit come from the drawing (`labcraft_diagram::fields_for`), as
//! `wire.connect` judges a path (commands.md 9.11); the path is written by one `wire.connect`.

use egui::Pos2;
use labcraft_diagram::{Drawing, FieldFit, FieldOf, Holds, PillOf, Port, fields_for};

use crate::Intent;

/// `wire`, an [`Intent::Wire`] from a value, from its field `path` instead.
pub fn with_field(mut wire: Intent, path: &str) -> Intent {
    if let Intent::Wire { from, .. } = &mut wire {
        from.push('.');
        from.push_str(path);
    }
    wire
}

/// The pill of a field under `at`, in units, among those shown: its input, by its index in [`Drawing::ports`], and its place in
/// [`Port::pills`].
pub(crate) fn pill_under(drawing: &Drawing, at: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<(usize, usize)> {
    drawing.ports.iter().enumerate().find_map(|(port, input)| {
        let pill = input.pills.iter().position(|pill| crate::fields::units(pill.area).expand(1.0).contains(at))?;
        visible(input.within).then_some((port, pill))
    })
}

/// Why no command changes the field of the pill `pill` of the input `port`, when none does: the pill is before the edge of a structure, where
/// an outer value enters and a line that gives it a second name (`m = s.low`) reads the field; or it is that of an element of an array written
/// where it is read, which has no name of its own (commands.md 9.2).
pub(crate) fn no_list(drawing: &Drawing, (port, pill): (usize, usize)) -> Option<&'static str> {
    let input = drawing.ports.get(port)?;
    if input.name.is_empty() && input.holds != Holds::Wire {
        return Some("A line outside the structure reads this field: change it in the view `Text`");
    }
    let element = input.pills.get(pill).is_some_and(|pill| pill.of == PillOf::Element);
    element.then_some("This field is in an array written in place: change it in the view `Text`")
}

/// A click on the pill of the field that an input reads, `at` as [`pill_under`] gives it (notation 2.7): the list of the fields of the value
/// where its wire starts, the field it reads chosen, or why it opens none. The wire chosen replaces that wire alone, so the other bound of a
/// range stays, its route kept when the input reads that value by its name; a line that reads the field for it (`m = s.low`) stays.
pub(crate) fn of_pill(drawing: &Drawing, at: (usize, usize)) -> Result<Intent, String> {
    let unknown = || "Its value is of a type whose fields are not known".to_owned();
    if let Some(why) = no_list(drawing, at) {
        return Err(why.to_owned());
    }
    let input = drawing.ports.get(at.0).filter(|input| !input.name.is_empty()).ok_or_else(unknown)?;
    let pill = input.pills.get(at.1).ok_or_else(unknown)?;
    let to = if pill.of == PillOf::End { format!("{}.1", input.name) } else { input.name.clone() };
    // The input as the wire of this pill alone reads it.
    let input = &Port { value: pill.value.clone(), group: pill.group, ..input.clone() };
    let (source, from) = start_of(drawing, input).ok_or_else(unknown)?;
    let value = from.split('.').next().unwrap_or_default();
    // An input that reads the value by its own name sees it; the name that a notch shows is that of a line outside.
    if (source.notch || input.value != source.value) && hidden(drawing, input, source, value) {
        return Err(format!("`{value}` cannot be seen from there: a value of the same name hides it (R-3)"));
    }
    let offers: Vec<FieldFit> = fields_for(drawing, source, input);
    if offers.is_empty() {
        return Err(unknown());
    }
    let wire = Intent::Wire {
        from,
        to,
        arm: (!input.arm.is_empty()).then(|| input.arm.clone()),
        replace: true,
        accept_mismatch: false,
        routes: Vec::new(),
        branch: false,
        through: Vec::new(),
        open: None,
    };
    Ok(Intent::ListFields { offers, wire: Box::new(wire), current: pill.path.clone() })
}

/// The terminal of the value where the wire of `input` starts, and how `wire.connect` names that value: whatever name `input` reads the
/// value by; a notch by the path that the notch shows (`s`, `s.inner`), which a line outside reads. When a line inside gives that name
/// again (`s = m`) and `input` reads the name from that line, the terminal is still the notch: [`hidden`] tells that the name is taken.
fn start_of<'d>(drawing: &'d Drawing, input: &Port) -> Option<(&'d Port, String)> {
    let wire = drawing.groups.get(input.group?)?.wire.as_ref()?;
    let start = wire.readers.first()?.1.first();
    let gives = |port: &&Port| match port.notch {
        true => port.within == input.within && start.copied() == Some(port.wired_at.unwrap_or((port.x, port.y))),
        false => !port.input && port.group == input.group,
    };
    let found = drawing.ports.iter().find(gives)?;
    if found.value == input.value
        && let Some(seen) = crate::wiring::named_source_of(drawing, input).and_then(|seen| drawing.ports.get(seen))
    {
        return Some((seen, crate::wiring::start_name(drawing, seen)));
    }
    let from = if found.notch { found.value.clone() } else { crate::wiring::start_name(drawing, found) };
    (!from.is_empty()).then_some((found, from))
}

/// Whether a body from that of `input` out to that of `source`, which is left out, gives the name `value` to another value (R-3), by a
/// terminal or by a line that draws no node (`s = t`).
fn hidden(drawing: &Drawing, input: &Port, source: &Port, value: &str) -> bool {
    let outer = |body: usize| drawing.bodies.get(body)?.owner.and_then(|owner| drawing.placed.get(owner)).map(|node| node.body);
    std::iter::successors(Some(input.body), |&body| outer(body))
        .take_while(|&body| body != source.body)
        .any(|body| drawing.binds(body, value, drawing.ports.iter().filter(|port| port.value == value)))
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
