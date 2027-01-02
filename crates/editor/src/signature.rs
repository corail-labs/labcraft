//! The signature on the canvas (visual notation 2.4; decisions of the owner, 2026-11-19): the terminals of the frame of
//! the function, renamed, typed, given a default or removed; a terminal of a node that holds nothing made an input or an
//! output of the function by its context menu, and one that holds something too by a wire dropped on the edge of the
//! frame. The canvas says what it asks; the commands judge it again (`signature.*`, commands.md 6.7).

use std::collections::BTreeSet;

use egui::{Pos2, Vec2};
use kit_i18n::{Said, en, says};
use labcraft_diagram::{Drawing, Holds, Port, Refusal, Shape, type_asked};
// For a value, `taken` comes from `names_taken`; `signature.add` and `constant.add` judge the name again.
pub use labcraft_format::fresh;
use labcraft_format::{Lexer, TokenKind};
use labcraft_types::{Interner, Report};

use crate::Intent;
use crate::fields::FieldKind;

/// What stands for a default longer than a field in place opens with, which the drawing does not give.
const TOO_LONG: &str = "…";

/// Whether a default as the drawing gives it is cut (a long text ends with `…`): a field would write the cut text, so
/// none opens on it, and the `Text` view edits it.
pub fn default_is_cut(default: &str) -> bool {
    default.ends_with('…')
}

/// What the canvas says of a default too long to edit in a field.
pub(crate) fn cut_default_why() -> Said {
    says!("This default is too long to edit here: edit it in the {view} view", view = says!("Text"))
}

/// A terminal of the frame of the function, as `signature.*` names it: `input x` or `output x`. None for another port.
pub fn frame_terminal(port: &Port) -> Option<String> {
    if !of_the_function(port) || port.caption.is_empty() {
        return None;
    }
    // An input of the function gives a value (no wire reaches it); an output takes one.
    Some(if port.input { format!("output {}", port.caption) } else { format!("input {}", port.caption) })
}

/// Whether a port is a terminal of the frame of the function.
pub(crate) fn of_the_function(port: &Port) -> bool {
    port.frame && port.placed.is_none()
}

/// The height of a port from the origin of the frame of the function (spec 11), in units: what `input x at y` writes.
pub fn frame_height(drawing: &Drawing, port: &Port) -> Option<i64> {
    let origin = drawing.bodies.first()?.origin.1;
    Some(crate::rerouting::unit(port.y - origin))
}

/// The name of a function without its library: `settle` of `dmm_driver.settle`, as its file and its title name it.
pub fn own_name(function: &str) -> &str {
    function.rsplit('.').next().unwrap_or(function)
}

/// The frame of the function, in units: its left, top, right and bottom.
pub(crate) fn function_frame(drawing: &Drawing) -> Option<(f32, f32, f32, f32)> {
    let body = drawing.bodies.first()?;
    let (x, y, width, height) = body.frame;
    Some((x as f32 / 100.0, y as f32 / 100.0, (x + width) as f32 / 100.0, (y + height) as f32 / 100.0))
}

/// The edge of the frame of the function at `at`, within `reach` units: `Some(true)` for its left edge, where its inputs
/// are, `Some(false)` for its right edge.
pub(crate) fn function_edge(drawing: &Drawing, at: Pos2, reach: f32) -> Option<bool> {
    let (left, top, right, bottom) = function_frame(drawing)?;
    if at.y < top - reach || at.y > bottom + reach {
        return None;
    }
    let (to_left, to_right) = ((at.x - left).abs(), (at.x - right).abs());
    match (to_left <= reach, to_right <= reach) {
        (true, true) => Some(to_left <= to_right),
        (true, false) => Some(true),
        (false, true) => Some(false),
        (false, false) => None,
    }
}

/// Where the field of a new terminal opens, in units: on the edge of its side, at the height `y`.
pub(crate) fn edge_field_at(drawing: &Drawing, input: bool, y: f32) -> Pos2 {
    match function_frame(drawing) {
        Some((left, _, _, _)) if input => Pos2::new(left + 4.0, y - 8.0),
        Some((_, _, right, _)) => Pos2::new(right - 120.0, y - 8.0),
        None => Pos2::new(0.0, y - 8.0),
    }
}

/// The name that a value made from the terminal `caption` takes before its number (N-14): a variadic value or a field of
/// a template is named `parts.2`, and its name is what follows the last dot; `otherwise` when that is no name, as the text of a selector
/// (`?`, `true`, `2.5 V`) is none.
pub(crate) fn base_name<'a>(caption: &'a str, otherwise: &'a str) -> &'a str {
    caption.rsplit('.').next().filter(|base| labcraft_format::is_name(base)).unwrap_or(otherwise)
}

/// The name that a constant made from the terminal `caption` takes before its number (notation 2.7, "Moving"): the name
/// of that input, or `constant` when it says nothing, a name of one letter (`a` and `b` of `core`) or none (decision of
/// the owner, 2026-12-17).
pub(crate) fn constant_base(caption: &str) -> &str {
    let base = base_name(caption, labcraft_diagram::NAMELESS);
    if base.chars().count() == 1 { labcraft_diagram::NAMELESS } else { base }
}

/// The names that a value made by a gesture cannot take, or would hide: those that the drawing shows (the terminals of the
/// frame of the function, the values on the wires and the nodes), those that a line binds and the drawing does not show, the
/// elements that the function can name, the names that the imports of its file bind, and the types of its library but the
/// opaque ones (R-1).
pub(crate) fn names_taken(drawing: &Drawing) -> BTreeSet<String> {
    let mut taken = BTreeSet::new();
    for port in &drawing.ports {
        if port.frame && port.placed.is_none() && !port.caption.is_empty() {
            taken.insert(port.caption.clone());
        }
        if !port.value.is_empty() && port.value != "_" {
            taken.insert(port.value.clone());
        }
    }
    for placed in &drawing.placed {
        if !placed.name.is_empty() {
            taken.insert(placed.name.trim_start_matches('#').to_owned());
        }
    }
    taken.extend(drawing.unshown_names.iter().cloned());
    taken.extend(drawing.nameable.iter().map(|element| element.name.clone()));
    taken.extend(drawing.imported.iter().cloned());
    taken.extend(drawing.refused_types.iter().cloned());
    taken
}

/// What a terminal of a node that holds nothing can become (notation 2.4): an input of the function for an input, an
/// output for an output; its type as the language writes it, when `check` knows it. None for another terminal.
pub(crate) fn makeable(drawing: &Drawing, at: usize) -> Option<(bool, Option<String>)> {
    let port = drawing.ports.get(at).filter(|port| !port.frame && makes(port))?;
    let free =
        if port.input { matches!(port.holds, Holds::Missing | Holds::Default(_) | Holds::Hole | Holds::Nothing) } else { port.group.is_none() };
    if !free {
        return None;
    }
    Some((port.input, known_type(drawing, port).cloned()))
}

/// The type of `port` as the language writes it, when `check` knows it.
fn known_type<'a>(drawing: &'a Drawing, port: &Port) -> Option<&'a String> {
    port.ty.and_then(|ty| drawing.types.get(ty)).filter(|ty| !ty.is_empty())
}

/// What an input of a structure that takes a constant can become from its menu (notation 2.6, #831): an input of the
/// function, when it holds nothing, a hole or a constant, which becomes the default of the new input ([`cut_constant`]
/// greys it when a field does not edit that constant);
/// its type as for [`makeable`], and for the initial value of a carry that of its carry. None for another terminal.
fn makeable_of_a_structure(drawing: &Drawing, at: usize) -> Option<(bool, Option<String>)> {
    let port = drawing.ports.get(at)?;
    let placed = port.placed?;
    let structure = drawing.placed.get(placed).is_some_and(|node| !node.holds.is_empty());
    let free = matches!(port.holds, Holds::Constant(_) | Holds::Missing | Holds::Hole | Holds::Nothing);
    if !structure || !free || !crate::fields::takes_constant(drawing, port) {
        return None;
    }
    // The initial value of a carry, which the drawing does not type, has the type of its carry.
    let carry = labcraft_diagram::carry_started(drawing, placed, port);
    let ty = std::iter::once(port).chain(carry).find_map(|found| known_type(drawing, found));
    Some((true, ty.cloned()))
}

/// What the context menu of the terminal `at` makes a terminal of the function: an input of a structure, else
/// [`makeable`].
pub(crate) fn in_the_menu(drawing: &Drawing, at: usize) -> Option<(bool, Option<String>)> {
    makeable_of_a_structure(drawing, at).or_else(|| makeable(drawing, at))
}

/// Whether the terminal `at` holds a constant too long for a field, whose text the drawing does not give: the default
/// of an input made from it would be cut, so its entry is greyed (decision of the owner, 2026-12-22, #831).
pub(crate) fn cut_constant(drawing: &Drawing, at: usize) -> bool {
    drawing.ports.get(at).is_some_and(crate::fields::is_cut)
}

/// The name an input of the function made from the terminal `port` takes before its number (N-14): that of the terminal;
/// for a `next`, the carry it gives, as the drawing names its part; an `until`, a reserved word (spec 14), `stop`.
fn made_base(port: &Port, input: bool) -> &str {
    if let Some(carry) = labcraft_diagram::carry_of(port).filter(|_| port.input) {
        return carry;
    }
    match port.caption.as_str() {
        "" if input => "input",
        "" => "output",
        "until" => "stop",
        caption => caption,
    }
}

/// The name of the output that a structure gives the input `port` when a wire drawn back from it asks for one (notation 2.6): that of the input,
/// numbered when taken (N-14). To an output of the function, whose name is taken, `wire.connect` then gives its own (notation 2.4).
pub(crate) fn asked_name(drawing: &Drawing, port: &Port) -> String {
    let base = match made_base(port, true) {
        "input" if port.caption.is_empty() => "value",
        base => base,
    };
    fresh(base_name(base, "value"), &names_taken(drawing))
}

/// "Make an input of the function", "Make an output of the function": `signature.add` and `wire.connect` in one step,
/// the terminal named after the terminal of the node, or of the structure, whose constant becomes its default. None when
/// it cannot be made, its type is not known, or its constant is cut.
pub(crate) fn make(drawing: &Drawing, at: usize) -> Option<Intent> {
    let (_, ty) = in_the_menu(drawing, at)?;
    let ty = ty.filter(|_| !cut_constant(drawing, at))?;
    let port = drawing.ports.get(at)?;
    Some(made(drawing, port, ty, None))
}

/// The terminal of the function of type `ty` that the input or the output `port` becomes, at the height `y` when one is chosen. What the input holds is
/// replaced, and its constant becomes the default.
pub(crate) fn made(drawing: &Drawing, port: &Port, ty: String, y: Option<i64>) -> Intent {
    let input = port.input;
    let mut taken = names_taken(drawing);
    // The value of an output is the one the output takes: its own name is free for it, unless it gives an output of the function already.
    let given = || drawing.ports.iter().any(|other| of_the_function(other) && other.caption == port.value);
    if !input && !given() {
        taken.remove(&port.value);
    }
    let name = fresh(base_name(made_base(port, input), "value"), &taken);
    if input {
        let default = (matches!(port.holds, Holds::Constant(_)) || starts_from_a_constant(port)).then(|| port.literal.clone());
        let (arm, replace) = (crate::fields::arm_of(port), holds_something(port));
        Intent::MakeTerminal { terminal: format!("input {name}"), ty, from: name, to: port.name.clone(), arm, default, replace, y }
    } else {
        let (terminal, from) = (format!("output {name}"), crate::wiring::start_name(drawing, port));
        // A value that has the name of the new output gives it as soon as it is there (commands.md 6.7, `wire.occupied`).
        let replace = name == port.value;
        Intent::MakeTerminal { to: terminal.clone(), terminal, ty, from, arm: None, default: None, replace, y }
    }
}

/// Whether `port` is the range that a `for` walks from a constant to a wired end (`0..n`): it is its start that the name of the input means
/// (commands.md 9.2), so a new wire replaces that constant, and the end keeps its wire.
pub(crate) fn starts_from_a_constant(port: &Port) -> bool {
    port.input && port.holds == Holds::Wire && !port.literal.is_empty() && !port.literal.starts_with('[')
}

/// Whether an input holds a wire or a constant, which a new wire replaces.
pub(crate) fn holds_something(port: &Port) -> bool {
    port.input && matches!(port.holds, Holds::Wire | Holds::Constant(_))
}

/// Whether a wire from `port` makes a terminal on the edge of the function, or says why not ([`made_by_wire`]).
pub(crate) fn makes(port: &Port) -> bool {
    port.placed.is_some() && !port.name.is_empty() && !port.order && port.never.is_empty() && (port.input || !port.frame)
}

/// The type of what a wire from the terminal `at` makes on the edge of the function (notation 2.6, "A terminal made by a wire"), or why it makes
/// nothing: an input of it from any input of a node or of a structure, wired or not, but for an `after:` and for what no wire reaches; an output from
/// any output, read or not. None from another terminal: one of the function, or a value that a structure gives its body.
pub(crate) fn made_by_wire(drawing: &Drawing, at: usize) -> Option<Result<String, Refusal>> {
    let port = drawing.ports.get(at).filter(|port| makes(port))?;
    let refused = |code: &'static str, message: String| Some(Err(Refusal { code, message }));
    // Of a loop, or inside one.
    let looping = || drawing.bodies.iter().enumerate().any(|(body, found)| found.looping && drawing.body_within(port.body, body));
    if !port.input && looping() {
        return refused("wire.out_of_scope", format!("`{}` is inside a loop: take it out by the right edge of the loop first", port.name));
    }
    let asked = if port.input { type_asked(drawing, port) } else { known_type(drawing, port).map_or("", String::as_str) };
    if matches!(port.holds, Holds::Constant(_)) {
        if cut_constant(drawing, at) {
            return refused("params.invalid", en!("This constant is too long to become a default from here").to_owned());
        }
        if port.unknown || !is_whole_constant(&port.literal) {
            return refused("params.invalid", en!("What it holds is no constant that an input can have as its default").to_owned());
        }
    }
    // What it holds says more than the other input of its type variable.
    let held = port.held.and_then(|ty| drawing.types.get(ty)).map(String::as_str);
    match held.or(Some(asked)).filter(|ty| !ty.is_empty()) {
        Some(ty) => Some(Ok(ty.to_owned())),
        None => refused("params.invalid", en!("Its type is not known: add the terminal from the edge of the frame").to_owned()),
    }
}

/// Whether the constant `literal`, as the file writes it, is one of the language: no hole in it.
fn is_whole_constant(literal: &str) -> bool {
    let (mut names, mut report) = (Interner::new(), Report::new(1));
    let mut tokens = Lexer::new(literal, &mut names, &mut report);
    tokens.all(|token| token.is_ok_and(|token| token.kind != TokenKind::Question))
}

/// The title of the frame of the function (`fn settle`, notation 2): the name of the function, which a field renames,
/// and its box, in units. None when the drawing cuts the name (`…`): the field would write it cut.
fn title_box(drawing: &Drawing) -> Option<(String, egui::Rect)> {
    drawing.loose.iter().find_map(|shape| {
        let Shape::Text { runs, .. } = shape else { return None };
        let text: String = runs.iter().map(|run| run.text.as_str()).collect();
        let name = own_name(text.strip_prefix("fn ")?);
        if name.is_empty() || name.ends_with('…') {
            return None;
        }
        Some((name.to_owned(), text_box(shape)?))
    })
}

/// The title of the frame of the function under `unit`: the name of the function, and where its field opens.
pub(crate) fn title_under(drawing: &Drawing, unit: Pos2) -> Option<(String, Pos2)> {
    title_box(drawing).filter(|(_, rect)| rect.expand(2.0).contains(unit)).map(|(name, rect)| (name, rect.min))
}

/// The name of the function on the title of its frame, and where its field opens: F2 with nothing selected.
pub(crate) fn title(drawing: &Drawing) -> Option<(String, Pos2)> {
    title_box(drawing).map(|(name, rect)| (name, rect.min))
}

/// A text of the terminals of the frame of the function under `unit`: the name of a terminal, or the pill of the default
/// of an input. The field it opens, its text, and where.
pub(crate) fn text_under(drawing: &Drawing, unit: Pos2) -> Option<(FieldKind, String, Pos2, Option<usize>)> {
    let (index, part, rect) = label_under(drawing, unit)?;
    let port = drawing.ports.get(index)?;
    let terminal = frame_terminal(port)?;
    match part {
        LabelPart::Name => Some((FieldKind::TerminalName { terminal }, port.caption.clone(), rect.min, None)),
        LabelPart::Default => {
            let default = default_at(drawing, index);
            (!default_is_cut(&default)).then_some((FieldKind::TerminalDefault { terminal }, default, rect.min, Some(index)))
        }
    }
}

/// The terminal of the frame of the function whose name, or the pill of whose default, is under `unit`: what a drag
/// there moves along its edge (notation 2.6, #380). By its index in [`Drawing::ports`].
pub(crate) fn terminal_by_label(drawing: &Drawing, unit: Pos2) -> Option<usize> {
    label_under(drawing, unit).map(|(port, ..)| port)
}

/// The terminal of the frame of the function whose name, not the box of its default, is under `unit`: what a click there
/// starts a wire from (notation 2.7).
pub(crate) fn terminal_by_name(drawing: &Drawing, unit: Pos2) -> Option<usize> {
    label_under(drawing, unit).filter(|(_, part, _)| matches!(part, LabelPart::Name)).map(|(port, ..)| port)
}

/// The box of a text of the drawing, in units; none for another shape.
pub(crate) fn text_box(shape: &Shape) -> Option<egui::Rect> {
    let Shape::Text { x, y, size, width, .. } = shape else { return None };
    let size = *size as f32 / 100.0;
    let (left, baseline) = (*x as f32 / 100.0, *y as f32 / 100.0);
    Some(egui::Rect::from_min_max(Pos2::new(left, baseline - size), Pos2::new(left + *width as f32 / 100.0, baseline + size * 0.3)))
}

/// What of the label of a terminal of the frame of the function is under the pointer.
enum LabelPart {
    Name,
    /// The box of the default of an input, of whichever shape (notation 2.7), or the `?` in its place, with the line and the terminal
    /// that join it to the square.
    Default,
}

/// The square of a terminal of the frame of the function, in units; none for an element parameter, and for another terminal.
pub(crate) fn square_of(port: &Port) -> Option<egui::Rect> {
    port.square.filter(|_| port.placed.is_none()).map(crate::fields::units)
}

/// Whether `unit` is on what stands outside of the frame of the function for its input `port` (notation 2): the box of its default, or the
/// `?` in its place, with the line and the terminal that join it to the square. Not on the square, however near the box is.
pub(crate) fn is_outside(port: &Port, unit: Pos2) -> bool {
    let Some(area) = port.constant.filter(|_| !port.input && frame_terminal(port).is_some()).map(crate::fields::units) else { return false };
    let Some(square) = square_of(port) else { return area.expand(2.0).contains(unit) };
    let joined = egui::Rect::from_min_max(Pos2::new(area.right(), square.top()), Pos2::new(square.left(), square.bottom()));
    (area.expand(2.0).contains(unit) || joined.contains(unit)) && !square.contains(unit)
}

/// The input of the function whose default, or the `?` in its place, is under `unit`, and the box of it (notation 2): what a click there
/// selects.
pub(crate) fn default_under(drawing: &Drawing, unit: Pos2) -> Option<(usize, egui::Rect)> {
    label_under(drawing, unit).filter(|(_, part, _)| matches!(part, LabelPart::Default)).map(|(port, _, area)| (port, area))
}

/// The name of a terminal of the frame of the function, or the box of its default, under `unit`: the terminal by its
/// index in [`Drawing::ports`], which of the two, and where it is.
fn label_under(drawing: &Drawing, unit: Pos2) -> Option<(usize, LabelPart, egui::Rect)> {
    let default = drawing.ports.iter().enumerate().find_map(|(index, port)| {
        let area = is_outside(port, unit).then_some(port.constant?)?;
        Some((index, LabelPart::Default, crate::fields::units(area)))
    });
    if default.is_some() {
        return default;
    }
    name_boxes(drawing).find(|(_, rect)| rect.expand(2.0).contains(unit)).map(|(port, rect)| (port, LabelPart::Name, rect))
}

/// The name of each terminal of the frame of the function, as drawn: the terminal by its index in [`Drawing::ports`], and
/// the box of its text, in units. What a double-click renames, and what the tree of AccessKit places (notation 2.6).
pub(crate) fn name_boxes(drawing: &Drawing) -> impl Iterator<Item = (usize, egui::Rect)> {
    let point = |port: &Port| Pos2::new(port.x as f32, port.y as f32) / 100.0;
    let terminals: Vec<(usize, &Port)> = drawing.ports.iter().enumerate().filter(|(_, port)| frame_terminal(port).is_some()).collect();
    // The box of a default is no name, even when it reads like its parameter (`measure: fn(f64) -> (f64) = measure`).
    frame_texts(drawing).filter_map(move |(text, rect)| {
        if terminals.iter().any(|(_, port)| is_outside(port, rect.center())) {
            return None;
        }
        // The terminal of that line: the nearest of the frame of the function.
        // An input and an output may share a row: the nearest on both axes.
        let &(index, port) = terminals.iter().min_by(|(_, a), (_, b)| rect.distance_to_pos(point(a)).total_cmp(&rect.distance_to_pos(point(b))))?;
        // A long name is drawn cut, its end an `…`.
        let named = text == port.caption || text.strip_suffix('…').is_some_and(|start| port.caption.starts_with(start));
        (is_on_row(rect, point(port)) && named).then_some((index, rect))
    })
}

/// The texts at the edges of the frame of the function, the names of its terminals among them, each with its box, in units.
pub(crate) fn frame_texts(drawing: &Drawing) -> impl Iterator<Item = (String, egui::Rect)> {
    let shapes = drawing.groups.iter().filter(|group| group.terminals.is_some() && group.placed.is_none()).flat_map(|group| &group.shapes);
    shapes.filter_map(|shape| match shape {
        Shape::Text { runs, .. } => Some((runs.iter().map(|run| run.text.as_str()).collect(), text_box(shape)?)),
        _ => None,
    })
}

/// Whether a text of [`frame_texts`] is on the row of the terminal at `point`.
pub(crate) fn is_on_row(text: egui::Rect, point: Pos2) -> bool {
    (point.y - text.center().y).abs() <= 12.0
}

/// The default of an input of the function as the file writes it, whole, whatever its box shows of it; `…` for one that is
/// too long for a field; empty when it has none.
pub(crate) fn default_at(drawing: &Drawing, port: usize) -> String {
    match drawing.ports.get(port) {
        Some(port) if port.literal.is_empty() && port.constant.is_some() && !port.required => TOO_LONG.to_owned(),
        Some(port) => port.literal.clone(),
        None => String::new(),
    }
}

/// The default of the input of the function `terminal` (`input low`), as [`default_at`] gives it; empty when it has none.
pub fn frame_default(drawing: &Drawing, terminal: &str) -> String {
    let port = drawing.ports.iter().position(|port| frame_terminal(port).as_deref() == Some(terminal) && !port.input);
    port.map(|port| default_at(drawing, port)).unwrap_or_default()
}

/// The field of a terminal of the frame, from its menu: where it opens, by its terminal.
pub(crate) fn field_by(drawing: &Drawing, at: usize) -> Pos2 {
    drawing.ports.get(at).map_or(Pos2::ZERO, |port| Pos2::new(port.x as f32, port.y as f32) / 100.0 + Vec2::new(8.0, -8.0))
}
