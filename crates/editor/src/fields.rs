//! The fields in place of the canvas (visual notation 2.6): a double-click on the name of a node, on a pill of a
//! constant, on a dot of a default or on a hole, F2, "Label…" of the context menu, and the template of a `string.format`
//! inserted. Enter, or a click elsewhere, writes what was typed (decision of the owner, 2026-11-17); Escape writes
//! nothing. A command that refuses leaves the field open, its text kept, a red border and the message under it.

use egui::{Pos2, Rect, Vec2};
use labcraft_diagram::{Area, Drawing, Holds, Opening, Port, Shape};

use crate::arrays;
use crate::select::Index;
use crate::sources::{self, Offers};
use crate::wiring::centre;
use crate::{Canvas, Frame, Input, Intent};

/// What a field writes, and the command that the host sends for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// `value.rename` of a value, or of a label (`#close`).
    Rename { value: String },
    /// `node.set_label` on the node that starts on `line`, which has no label yet.
    Label { line: u32 },
    /// `input.set_constant` on the input `to`, with `replace`; an empty text clears the constant `held`
    /// (`input.clear_constant`), and does nothing on a dot or a hole.
    Constant { to: String, held: bool },
    /// `constant.set`: the value of the named constant `constant`, from its pill; an empty text writes nothing (#380).
    NamedConstant { constant: String },
    /// `input.set_constant` on the element `to` of an enlarged array (`k.1`), with `replace`; an empty text writes nothing,
    /// so that the array keeps no hole and stays a constant (notation 2.7, "Size").
    Element { to: String },
    /// `input.add_value` on the enlarged array `array`, then `input.set_constant` on its new element, at `place`, in one
    /// `commands.batch`: its `+` (notation 2.7, "Size"). An empty text writes nothing.
    AddElement { array: String, place: usize },
    /// `node.set_template` on a `string.format`.
    Template { node: String },
    /// `structure.add_arm`: the patterns of a new arm (notation 2.6).
    AddArm { structure: String },
    /// `structure.set_patterns` of the arm `arm`, by its patterns.
    Patterns { structure: String, arm: String },
    /// `structure.add_carry`: `name = initial`, or `name: type = initial`.
    AddCarry { structure: String },
    /// `signature.rename` of a terminal of the frame of the function, `input x` or `output x`.
    TerminalName { terminal: String },
    /// `signature.set_default` of an input of the function; an empty text makes it required.
    TerminalDefault { terminal: String },
    /// `signature.add`: `name: type`, or `name: type = default` for an input; with no type, the host opens the list of
    /// types (decision of the owner, 2026-11-19).
    AddTerminal { input: bool },
    /// `function.rename` of the function shown, from the title of its frame (decision of the owner, 2026-11-19).
    FunctionName,
    /// `function.extract` of `nodes`: the name of the new function (commands.md 9.8).
    Extract { nodes: Vec<String> },
}

/// A field open on the canvas.
#[derive(Clone, Debug)]
pub(crate) struct Field {
    pub kind: FieldKind,
    pub text: String,
    /// What it opened with: Enter on it unchanged writes nothing.
    original: String,
    /// Its top-left corner, in units, and the node it follows.
    at: Pos2,
    placed: Option<usize>,
    /// Why the last command refused, shown under it.
    error: Option<String>,
    /// Written, and the answer not back yet.
    pending: bool,
    focused: bool,
    /// For the source of an arm of an `events`, the list of sources under it (notation 2.6).
    pub(crate) offers: Option<Offers>,
    /// A row of that list wrote its name: the field takes the keyboard back, its cursor after the text.
    refocus: bool,
}

impl Field {
    fn new(kind: FieldKind, text: String, at: Pos2, placed: Option<usize>) -> Field {
        Field { kind, original: text.clone(), text, at, placed, error: None, pending: false, focused: false, offers: None, refocus: false }
    }
}

/// The list of sources of the field of an arm of the structure `placed`, when it is an `events` (notation 2.6): what has
/// no arm yet, the source of the arm whose patterns change being its own.
fn source_offers(drawing: &Drawing, index: &Index, placed: usize, kind: &FieldKind) -> Option<Offers> {
    let offers = |but| Some(Offers::new(sources::names(sources::unarmed(drawing, index, placed, but)?)));
    match kind {
        FieldKind::AddArm { .. } => offers(None),
        // Every row until the patterns change.
        FieldKind::Patterns { arm, .. } => Some(offers(Some(arm.as_str()))?.opened_on(arm)),
        _ => None,
    }
}

/// A text of a node, where it is in units.
pub(crate) struct Written {
    pub rect: Rect,
    pub text: String,
    /// The capsule drawn around it when it is in a pill (`pill.fill`), a tag or a hole, else its own box: the whole pill
    /// takes a click, not only its text.
    pub capsule: Rect,
}

/// The texts of the group of a node.
pub(crate) fn texts_of(drawing: &Drawing, placed: usize) -> Vec<Written> {
    let mut found = Vec::new();
    for group in drawing.groups.iter().filter(|group| group.placed == Some(placed) && group.is_node()) {
        let capsules: Vec<Rect> = group
            .shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Rect { x, y, width, height, paint, .. } if paint.fill_token() == Some("pill.fill") => {
                    Some(Rect::from_min_size(Pos2::new(*x as f32, *y as f32) / 100.0, Vec2::new(*width as f32, *height as f32) / 100.0))
                }
                _ => None,
            })
            .collect();
        for shape in &group.shapes {
            if let Shape::Text { x, y, size, width, runs, .. } = shape {
                let text: String = runs.iter().map(|run| run.text.as_str()).collect();
                let size = *size as f32 / 100.0;
                let (left, baseline) = (*x as f32 / 100.0, *y as f32 / 100.0);
                let rect = Rect::from_min_max(Pos2::new(left, baseline - size), Pos2::new(left + *width as f32 / 100.0, baseline + size * 0.3));
                let capsule = capsules.iter().copied().find(|capsule| capsule.contains(rect.center())).unwrap_or(rect);
                found.push(Written { rect, text, capsule });
            }
        }
    }
    found
}

/// The values that a node gives, by its outputs.
fn values_of(drawing: &Drawing, placed: usize) -> Vec<String> {
    drawing
        .ports
        .iter()
        .filter(|port| port.placed == Some(placed) && !port.input && !port.frame && !port.value.is_empty() && port.value != "_")
        .map(|port| port.value.clone())
        .collect()
}

/// The text of a template as the field shows it: between its quotes, which the host writes back (decision of the owner,
/// 2026-11-17), so that what one types over it is the template.
pub fn unquoted(literal: &str) -> String {
    let inner = literal.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
    inner.unwrap_or(literal).to_owned()
}

/// Where a field opens on an input with no pill, from its terminal, in units.
const BESIDE: Vec2 = Vec2::new(24.0, 6.0);

/// Whether an input takes a constant from the canvas (notation 2.6): an input of a node, named, not `after:` nor the
/// template of a `string.format`, nor an input of a structure (decision of the owner, 2026-11-29).
pub(crate) fn takes_constant(drawing: &Drawing, port: &Port) -> bool {
    let of_a_node = port.placed.and_then(|placed| drawing.placed.get(placed)).is_some_and(|node| node.holds.is_empty());
    port.input && !port.frame && !port.order && !port.name.is_empty() && port.never.is_empty() && of_a_node
}

/// Whether "Constant…" and Enter open a field on the input (notation 2.6), without reading where.
pub(crate) fn opens_field(drawing: &Drawing, port: &Port) -> bool {
    takes_constant(drawing, port) && opening(port).is_some()
}

/// What the field of an input opens with, as the file writes it, and whether it holds a constant (notation 2.6): its
/// constant, its default, or nothing on a hole, a wire or a missing input. None for a constant too long for a field, and
/// for what holds nothing that a field edits.
fn opening(port: &Port) -> Option<(bool, String)> {
    match &port.holds {
        Holds::Constant(_) if port.literal.is_empty() => None,
        Holds::Constant(_) => Some((true, port.literal.clone())),
        Holds::Default(text) => Some((false, text.clone())),
        Holds::Hole | Holds::Wire | Holds::Missing => Some((false, String::new())),
        Holds::Nothing => None,
    }
}

/// A box of a drawing, in units.
pub(crate) fn units((x, y, width, height): Area) -> Rect {
    Rect::from_min_size(Pos2::new(x as f32, y as f32) / 100.0, Vec2::new(width as f32, height as f32) / 100.0)
}

/// The box of what `port` holds, a constant or a hole (`?`, notation 2.5), where the drawing puts it, moved by `offset`.
fn box_of(port: &Port, offset: Vec2) -> Option<Rect> {
    port.constant.filter(|_| matches!(port.holds, Holds::Constant(_) | Holds::Hole | Holds::Missing)).map(|area| units(area).translate(offset))
}

/// An input of a node under `unit` that a field edits, with the text it opens with, where, and its port, by its index in
/// [`Drawing::ports`] (notation 2.6): a constant or a hole, by the box of that input (two boxes may show the same text),
/// else the dot of a default, a hole or an input that holds nothing near its terminal; the template of a `string.format`.
pub(crate) fn input_under(drawing: &Drawing, placed: usize, unit: Pos2, offset: Vec2) -> Option<(FieldKind, String, Pos2, usize)> {
    let mut near: Option<(f32, FieldKind, String, Pos2, usize)> = None;
    for (index, port) in
        drawing.ports.iter().enumerate().filter(|(_, port)| port.placed == Some(placed) && port.input && !port.order && !port.name.is_empty())
    {
        // A wire is selected, not edited. An input that holds nothing opens the field of "Constant…", empty, where the
        // node takes a constant (#380).
        if port.holds == Holds::Wire || (port.holds == Holds::Missing && !takes_constant(drawing, port)) {
            continue;
        }
        let Some((held, opens_with)) = opening(port) else { continue };
        let point = centre(port) + offset;
        let pill = box_of(port, offset);
        let distance = match pill {
            Some(rect) if rect.expand(2.0).contains(unit) => 0.0,
            _ => point.distance(unit),
        };
        if distance > 6.0 || near.as_ref().is_some_and(|(best, ..)| *best <= distance) {
            continue;
        }
        let at = pill.map_or(point - BESIDE, |rect| rect.min) - offset;
        let (kind, text) = if port.never.is_empty() {
            (FieldKind::Constant { to: port.name.clone(), held }, opens_with)
        } else {
            match drawing.placed.get(placed) {
                Some(found) if !found.name.is_empty() => (FieldKind::Template { node: found.name.clone() }, unquoted(&opens_with)),
                _ => continue,
            }
        };
        near = Some((distance, kind, text, at, index));
    }
    near.map(|(_, kind, text, at, port)| (kind, text, at, port))
}

/// The box of an inline constant of a node under `unit`, which a drag takes off its terminal (notation 2.7): its input,
/// by its index in [`Drawing::ports`], and its box in units, of whichever shape (2.7).
pub(crate) fn pill_under(drawing: &Drawing, unit: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<(usize, Rect)> {
    held_under(drawing, unit, &|port| matches!(opening(port), Some((true, _))) && visible(port.within))
}

/// As [`pill_under`], the box of a hole too: what a double-click and a right-click take.
pub(crate) fn box_under(drawing: &Drawing, unit: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<(usize, Rect)> {
    held_under(drawing, unit, &|port| opening(port).is_some() && visible(port.within))
}

/// The box under `unit` of what an input that takes a constant holds, of those that `taken` says.
fn held_under(drawing: &Drawing, unit: Pos2, taken: &dyn Fn(&Port) -> bool) -> Option<(usize, Rect)> {
    drawing.ports.iter().enumerate().find_map(|(index, port)| {
        let found = box_of(port, Vec2::ZERO).filter(|found| found.expand(2.0).contains(unit))?;
        (takes_constant(drawing, port) && taken(port)).then_some((index, found))
    })
}

/// The field of the input `port` of a node (notation 2.6): what it opens with, where, and on which node. The constant it
/// holds as the file writes it, on its pill; its default, all of it selected; empty on a hole, a wire or nothing. None for
/// what takes no constant: an output, `after:`, the template of a `string.format`, and a constant too long for a field.
pub(crate) fn input_field(drawing: &Drawing, port: usize) -> Option<(FieldKind, String, Pos2, usize)> {
    let port = drawing.ports.get(port).filter(|port| takes_constant(drawing, port))?;
    let placed = port.placed?;
    let (held, text) = opening(port)?;
    let pill = if held { box_of(port, Vec2::ZERO) } else { None };
    let at = pill.map_or(centre(port) - BESIDE, |pill| pill.min);
    Some((FieldKind::Constant { to: port.name.clone(), held }, text, at, placed))
}

/// The label of a node, `#close`, when it has one.
fn label_of(drawing: &Drawing, placed: usize) -> Option<String> {
    drawing.placed.get(placed).map(|found| found.name.clone()).filter(|name| name.starts_with('#'))
}

impl Canvas {
    /// Whether a field is open: the keys of the canvas leave it the keyboard.
    pub fn field_open(&self) -> bool {
        self.field.is_some()
    }

    /// The command of the field refused: it stays open, with the message (decision of the owner, 2026-11-17).
    pub fn field_refused(&mut self, message: &str) {
        if let Some(field) = &mut self.field {
            field.pending = false;
            field.focused = false;
            field.error = Some(message.to_owned());
        }
    }

    /// The command of the field is done.
    pub fn close_field(&mut self) {
        self.refocus |= self.field.is_some();
        self.field = None;
    }

    /// A field holds a text typed and not written yet: changed from what it opened with, or written and its answer not
    /// back. Open and unchanged, it holds nothing (the gesture lock, architecture 12.5).
    pub fn typing(&self) -> bool {
        self.field.as_ref().is_some_and(|field| field.pending || field.text.trim() != field.original.trim())
    }

    /// A field written whose answer has not come: no other opens before it, so that the answer is its own.
    pub(crate) fn waiting(&self) -> bool {
        self.field.as_ref().is_some_and(|field| field.pending)
    }

    /// F2 (notation 2.6): the name of the node selected, or of the one whose terminal is in focus; on a node with no
    /// name, its label (decision of the owner, 2026-11-17); the name of the one terminal of the frame selected (2.4).
    /// False when there is no one node or terminal.
    pub fn edit_name(&mut self) -> bool {
        if self.waiting() {
            return false;
        }
        let Some(drawing) = self.drawing.clone() else { return false };
        // One terminal of the frame of the function selected: its name (notation 2.4).
        if self.found.nodes.is_empty()
            && let [terminal] = self.found.terminals.iter().filter_map(|&at| drawing.hints.get(at)?.selects.clone()).collect::<Vec<_>>().as_slice()
            && let Some(port) = drawing.ports.iter().position(|port| crate::signature::frame_terminal(port).as_deref() == Some(terminal.as_str()))
        {
            let caption = drawing.ports.get(port).map(|port| port.caption.clone()).unwrap_or_default();
            let at = crate::signature::field_by(&drawing, port);
            self.field = Some(Field::new(FieldKind::TerminalName { terminal: terminal.clone() }, caption, at, None));
            return true;
        }
        // Nothing selected: the name of the function, on the title of its frame.
        if self.found.is_empty()
            && self.port_focus.is_none()
            && let Some((name, at)) = crate::signature::title(&drawing)
        {
            self.field = Some(Field::new(FieldKind::FunctionName, name, at, None));
            return true;
        }
        let focused = self.port_focus.and_then(|at| drawing.ports.get(at)).and_then(|port| port.placed);
        let placed = match (focused, self.found.nodes.len()) {
            (Some(placed), _) => placed,
            (None, 1) => match self.found.nodes.first() {
                Some(&placed) => placed,
                None => return false,
            },
            _ => return false,
        };
        let texts = texts_of(&drawing, placed);
        if let Some(value) = values_of(&drawing, placed).into_iter().next() {
            let at = texts.iter().find(|written| written.text == value).map(|written| written.rect.min);
            let at = at.unwrap_or_else(|| self.corner_of(&drawing, placed));
            self.field = Some(Field::new(FieldKind::Rename { value: value.clone() }, value, at, Some(placed)));
            return true;
        }
        self.edit_label(placed)
    }

    /// "Label…" (notation 2.6): the label of a node, to change, or a new one.
    pub(crate) fn edit_label(&mut self, placed: usize) -> bool {
        if self.waiting() {
            return false;
        }
        let Some(drawing) = self.drawing.clone() else { return false };
        let Some(found) = drawing.placed.get(placed) else { return false };
        let corner = self.corner_of(&drawing, placed);
        let above = corner - Vec2::new(0.0, 14.0);
        match label_of(&drawing, placed) {
            Some(label) => {
                let at = texts_of(&drawing, placed)
                    .into_iter()
                    .find(|written| written.text.trim_end_matches(':') == label)
                    .map_or(above, |written| written.rect.min);
                self.field = Some(Field::new(FieldKind::Rename { value: label.clone() }, label, at, Some(placed)));
            }
            None if found.line > 0 => {
                self.field = Some(Field::new(FieldKind::Label { line: found.line }, "#".to_owned(), above, Some(placed)));
            }
            None => return false,
        }
        true
    }

    /// "Constant…" of the context menu of an input of a node, or Enter on one in focus (notation 2.6): the field of the
    /// double-click, also on an input that is wired or holds nothing; for what is picked and never typed, the list of its
    /// values, under the input and not at the pointer, which is on the menu or anywhere (2.7). A boolean has its list too:
    /// neither gesture says that it changes it. False when the input takes no constant.
    pub(crate) fn edit_input(&mut self, frame: &Frame, port: usize, intents: &mut Vec<Intent>) -> bool {
        if self.waiting() {
            return false;
        }
        let drawing = &frame.drawing;
        let Some((kind, text, at, placed)) = input_field(drawing, port) else { return false };
        let shaped = drawing.ports.get(port).map(|port| (port.opening, type_of(drawing, port.ty)));
        match shaped {
            Some((Opening::List | Opening::Toggle(_), ty)) if !ty.is_empty() => {
                let at = self.screen_of(at + frame.offset_of(Some(placed)));
                intents.push(Intent::PickConstant { kind, ty, category: false, current: text, at: Some(at) });
            }
            _ => self.field = Some(Field::new(kind, text, at, Some(placed))),
        }
        true
    }

    /// A field of a terminal of the frame of the function (notation 2.4): to rename it, type it, give it a default, or a
    /// new one on an edge. A new one writes what Enter has, even the text it opened with.
    pub(crate) fn edit_terminal(&mut self, kind: FieldKind, text: String, at: Pos2) -> bool {
        if self.waiting() {
            return false;
        }
        let adds = matches!(kind, FieldKind::AddTerminal { .. });
        let mut field = Field::new(kind, text, at, None);
        if adds {
            field.original = String::new();
        }
        self.field = Some(field);
        true
    }

    /// A field of a part of the structure `placed` (notation 2.6): what Enter writes is new, even when it is the text it
    /// opened with.
    pub(crate) fn edit_part(&mut self, placed: usize, kind: FieldKind, text: String) -> bool {
        if self.waiting() {
            return false;
        }
        let Some(drawing) = self.drawing.clone() else { return false };
        let at = crate::parts::field_at(&drawing, placed, &kind);
        let adds = matches!(kind, FieldKind::AddArm { .. } | FieldKind::AddCarry { .. });
        let offers = source_offers(&drawing, &self.index, placed, &kind);
        let mut field = Field::new(kind, text, at, Some(placed));
        if adds {
            field.original = String::new();
        }
        field.offers = offers;
        // A new arm that starts from what was searched goes on from its end.
        field.refocus = matches!(field.kind, FieldKind::AddArm { .. }) && !field.text.is_empty();
        self.field = Some(field);
        true
    }

    /// "Make a function…" (notation 2.6): the field of the name of the new function on the top-left node of `nodes`, the
    /// name proposed selected; Enter writes it as it is. False when none of them is drawn.
    pub fn edit_extract(&mut self, nodes: Vec<String>, proposed: String) -> bool {
        if self.waiting() {
            return false;
        }
        let Some(drawing) = self.drawing.clone() else { return false };
        let first = drawing
            .placed
            .iter()
            .enumerate()
            .filter(|(_, found)| !found.name.is_empty() && nodes.contains(&found.name))
            .min_by_key(|(_, found)| (found.y, found.x))
            .map(|(placed, _)| placed);
        let Some(placed) = first else { return false };
        let at = self.corner_of(&drawing, placed) - Vec2::new(0.0, 28.0);
        let mut field = Field::new(FieldKind::Extract { nodes }, proposed, at, Some(placed));
        field.original = String::new();
        self.field = Some(field);
        true
    }

    /// The template field of a `string.format` that quick insertion added, open as it arrives (notation 2.6). False
    /// while the drawing does not hold it yet.
    pub fn edit_template(&mut self, node: &str) -> bool {
        if self.waiting() {
            return false;
        }
        let Some(drawing) = self.drawing.clone() else { return false };
        let Some(placed) = drawing.placed.iter().position(|found| found.name == node) else { return false };
        let template = drawing.ports.iter().find(|port| port.placed == Some(placed) && port.input && !port.never.is_empty());
        let Some(port) = template else { return false };
        let literal = match &port.holds {
            Holds::Constant(_) if port.literal.is_empty() => return false,
            Holds::Constant(_) => port.literal.clone(),
            _ => "\"\"".to_owned(),
        };
        let at = box_of(port, Vec2::ZERO).map_or_else(|| self.corner_of(&drawing, placed), |pill| pill.min);
        self.field = Some(Field::new(FieldKind::Template { node: node.to_owned() }, unquoted(&literal), at, Some(placed)));
        true
    }

    fn corner_of(&self, drawing: &Drawing, placed: usize) -> Pos2 {
        drawing.placed.get(placed).map_or(Pos2::ZERO, |found| Pos2::new(found.x as f32, found.y as f32) / 100.0)
    }

    /// A double-click at `unit`: a field when it is on what one edits (notation 2.6); on a constant, what its shape says
    /// (2.7): a boolean changes, a box with an arrow asks the host for the list of its values, in `intents`. True when it
    /// did one of these.
    pub(crate) fn field_at(&mut self, frame: &Frame, unit: Pos2, intents: &mut Vec<Intent>) -> bool {
        if self.waiting() {
            return false;
        }
        let drawing = frame.drawing.clone();
        // The title of the frame of the function: its name.
        if frame.hovered.is_none()
            && let Some((name, at)) = crate::signature::title_under(&drawing, unit)
        {
            self.field = Some(Field::new(FieldKind::FunctionName, name, at, None));
            return true;
        }
        // A terminal of the frame of the function: its name, the pill of its default (notation 2.4).
        if frame.hovered.is_none()
            && let Some((kind, text, at, port)) = crate::signature::text_under(&drawing, unit)
        {
            let shaped = port.and_then(|port| drawing.ports.get(port)).map(|port| (port.opening, type_of(&drawing, port.ty)));
            self.open_constant(kind, text, at, None, shaped, intents);
            return true;
        }
        // The category of an `errors.make` or an `errors.raise_if`: the list of the categories (notation 2.7).
        let category = drawing.placed.iter().enumerate().find_map(|(index, node)| {
            let category = node.category.as_ref()?;
            let inside = units(category.area).translate(frame.offset_of(Some(index))).expand(2.0).contains(unit);
            (inside && self.index.node_shown(index, &|within| frame.visible(within))).then_some(category)
        });
        if let Some(category) = category {
            let kind = FieldKind::Constant { to: category.to.clone(), held: true };
            intents.push(Intent::PickConstant { kind, ty: String::new(), category: true, current: category.text.clone(), at: None });
            return true;
        }
        let Some(placed) = frame
            .hovered
            .or_else(|| {
                drawing.ports.iter().filter(|port| port.input && frame.visible(port.within)).find_map(|port| {
                    let at = centre(port) + frame.offset_of(port.placed);
                    (at.distance(unit) <= 8.0).then_some(port.placed).flatten()
                })
            })
            .or_else(|| {
                // Anywhere on the pill of a constant or on a hole, which lies outside the box of its node (#351); not
                // while nodes glide, where the pills are drawn away from their place in the drawing.
                let still = frame.offsets.is_none();
                let visible = |within: Option<usize>| frame.visible(within);
                still.then(|| box_under(&drawing, unit, &visible)).flatten().and_then(|(port, _)| drawing.ports.get(port)?.placed)
            })
        else {
            return false;
        };
        let offset = frame.offset_of(Some(placed));
        let texts = texts_of(&drawing, placed);
        let under = |text: &str| texts.iter().find(|written| written.text == text && written.rect.translate(offset).expand(2.0).contains(unit));
        // An input: a pill of a constant, a dot of a default, a hole; the template of a `string.format`.
        if let Some((kind, text, at, port)) = input_under(&drawing, placed, unit, offset) {
            let shaped = drawing.ports.get(port).map(|port| (port.opening, type_of(&drawing, port.ty)));
            self.open_constant(kind, text, at, Some(placed), shaped, intents);
            return true;
        }
        // The scroll bar of an enlarged array opens no field: two clicks on its track move its lines twice. Not at the coarse
        // zoom, which does not draw it.
        let coarse = self.viewport.zoom < labcraft_diagram::style::factor(labcraft_diagram::style::coarse_zoom());
        if frame.offsets.is_none() && !coarse && arrays::on_track(&drawing, unit, &|index| index == placed).is_some() {
            return true;
        }
        // An element of an enlarged array: its own field (notation 2.7, "Size"); of one that scrolls, an element that its box
        // shows. The column of the places, on its left, opens the field of the whole array, below.
        let element = drawing.placed.get(placed).filter(|node| !node.name.is_empty()).and_then(|node| {
            let array = node.array.as_ref()?;
            if units(array.places).translate(offset).contains(unit) {
                return None;
            }
            let (place, element) = array.elements.iter().enumerate().find(|(place, element)| {
                !element.literal.is_empty()
                    && self.arrays.element_area(node, *place).is_some_and(|shown| units(shown).translate(offset).contains(unit))
            })?;
            Some((node, array, place, element))
        });
        if let Some((node, array, place, element)) = element {
            // Half out of its box, it comes in whole first (decision of the owner, 2026-12-17).
            self.arrays.show(node, place);
            // What its shape says (2.7): a boolean changes, a value of a list is picked, any other has a field.
            let at = units(self.arrays.element_area(node, place).unwrap_or(element.area)).min;
            let to = format!("{}.{place}", node.name);
            let shaped = Some((element.opening, array.element_ty.clone()));
            self.open_constant(FieldKind::Element { to }, element.literal.clone(), at, Some(placed), shaped, intents);
            return true;
        }
        // The pill of a named constant: its value (#380).
        if let Some(node) = drawing.placed.get(placed).filter(|node| !node.literal.is_empty() && !node.name.is_empty())
            && let Some(pill) = node.constant.map(units).filter(|pill| pill.translate(offset).expand(2.0).contains(unit))
        {
            let kind = FieldKind::NamedConstant { constant: node.name.clone() };
            // Its type, that of its output.
            let ty = drawing.ports.iter().find(|port| port.placed == Some(placed) && !port.input).and_then(|port| port.ty);
            self.open_constant(kind, node.literal.clone(), pill.min, Some(placed), Some((node.opening, type_of(&drawing, ty))), intents);
            return true;
        }
        // The label of the node, and the name of a value it gives.
        if let Some(label) = label_of(&drawing, placed)
            && let Some(written) =
                texts.iter().find(|written| written.text.trim_end_matches(':') == label && written.rect.translate(offset).expand(2.0).contains(unit))
        {
            self.field = Some(Field::new(FieldKind::Rename { value: label.clone() }, label, written.rect.min, Some(placed)));
            return true;
        }
        for value in values_of(&drawing, placed) {
            if let Some(written) = under(&value) {
                self.field = Some(Field::new(FieldKind::Rename { value: value.clone() }, value, written.rect.min, Some(placed)));
                return true;
            }
        }
        false
    }

    /// A click on the `+` of the enlarged array `placed` (notation 2.7, "Size"): the list of the values of its elements when
    /// they are picked in one or are booleans, which are never typed, otherwise a field for the new element, on the `+`. Nothing while a field is open or waits
    /// for its answer: the click writes that one first.
    pub(crate) fn open_add_element(&mut self, drawing: &Drawing, placed: usize, intents: &mut Vec<Intent>) {
        if self.field.is_some() || self.waiting() {
            return;
        }
        let Some(node) = drawing.placed.get(placed) else { return };
        let Some(array) = &node.array else { return };
        // Its last element shows, and the new one once it is written (decision of the owner, 2026-12-17).
        self.arrays.show(node, array.count.saturating_sub(1));
        self.arrays.reveal(&node.name, array.count);
        let kind = FieldKind::AddElement { array: node.name.clone(), place: array.count };
        match array.elements.first().map(|element| element.opening) {
            Some(Opening::List | Opening::Toggle(_)) if !array.element_ty.is_empty() => {
                intents.push(Intent::PickConstant { kind, ty: array.element_ty.clone(), category: false, current: String::new(), at: None });
            }
            _ => self.field = Some(Field::new(kind, String::new(), units(array.plus).min, Some(placed))),
        }
    }

    /// What a double-click on a constant does, by its shape (notation 2.7), `shaped` giving it with its type: a boolean
    /// changes, a box with an arrow asks for the list of its values, any other opens the field of `kind`. Without a
    /// constant (a dot, a hole, nothing), `shaped` is of its type: the list for what is picked, a boolean among them, the
    /// field for the rest.
    fn open_constant(
        &mut self,
        kind: FieldKind,
        text: String,
        at: Pos2,
        placed: Option<usize>,
        shaped: Option<(Opening, String)>,
        intents: &mut Vec<Intent>,
    ) {
        match shaped {
            Some((Opening::Toggle(on), _)) => intents.push(Intent::Write { kind, text: (!on).to_string() }),
            // A type that `check` does not know has no list: its field.
            Some((Opening::List, ty)) if !ty.is_empty() => intents.push(Intent::PickConstant { kind, ty, category: false, current: text, at: None }),
            _ => self.field = Some(Field::new(kind, text, at, placed)),
        }
    }

    /// The field, over the canvas: Enter or a click elsewhere writes, Escape closes.
    pub(crate) fn show_field(&mut self, frame: &Frame, input: &mut Input) {
        let Some(field) = &mut self.field else { return };
        let zoom = self.viewport.zoom;
        let origin = self.viewport.origin;
        let unit = field.at.to_vec2() + frame.offset_of(field.placed);
        let corner = frame.rect.min + (unit - origin) * zoom;
        let red = frame.theme.color("mark.invalid");
        let mut written = None;
        let mut cancelled = false;
        // A row of the list of sources chosen with the arrows: Enter writes its name, and the field keeps the keyboard.
        if !field.pending
            && let Some(offers) = &mut field.offers
            && offers.keys(&frame.ctx, &mut field.text)
        {
            field.refocus = true;
        }
        let area =
            egui::Area::new(egui::Id::unique("labcraft-field-in-place")).order(egui::Order::Foreground).fixed_pos(corner).show(&frame.ctx, |ui| {
                let mut popup = egui::Frame::popup(ui.style());
                if field.error.is_some() {
                    popup = popup.stroke(egui::Stroke::new(1.5, red));
                }
                popup.show(ui, |ui| {
                    let width = (field.text.chars().count() as f32 * 8.0 + 24.0).clamp(if field.offers.is_some() { 200.0 } else { 64.0 }, 360.0);
                    // The area keeps the size of the last field shown, which would hold this one to it.
                    ui.set_min_width(width);
                    let edit = egui::TextEdit::singleline(&mut field.text).desired_width(width).interactive(!field.pending);
                    let output = edit.show(ui);
                    let response = output.response;
                    if !field.focused || field.refocus {
                        // With its filter at once: the arrows that choose a row, pressed on the next frame, must not move
                        // the focus onto the rows, which the text edit locks only from the frame after.
                        ui.memory_mut(|memory| memory.request_focus_with_filter(response.id, sources::ARROWS));
                        // All of it selected: one types over it (decision of the owner, 2026-11-17); after a source chosen, the
                        // cursor at its end, for `(x)`.
                        let mut state = output.state;
                        let end = egui::text::CCursor::new(field.text.chars().count());
                        let range = if field.refocus {
                            egui::text::CCursorRange::one(end)
                        } else {
                            egui::text::CCursorRange::two(egui::text::CCursor::new(0), end)
                        };
                        state.cursor.set_char_range(Some(range));
                        state.store(ui.ctx(), response.id);
                        field.focused = true;
                        field.refocus = false;
                    }
                    if let Some(error) = &field.error {
                        ui.label(egui::RichText::new(error.as_str()).color(red).small());
                    }
                    if let Some(offers) = &mut field.offers
                        && !field.pending
                        && offers.show(ui, &mut field.text)
                    {
                        field.refocus = true;
                    }
                    if response.lost_focus() && !field.pending {
                        if ui.input(|keys| keys.key_pressed(egui::Key::Escape)) {
                            cancelled = true;
                        } else {
                            written = Some(field.text.trim().to_owned());
                        }
                    }
                });
            });
        // A press on the list takes the focus from the text: it writes nothing, and the field takes it back. A pointer that
        // only rests there is no press: Enter still writes.
        let on_list = field.offers.is_some()
            && frame.ctx.input(|keys| {
                (keys.pointer.any_pressed() || keys.pointer.any_released())
                    && keys.pointer.interact_pos().is_some_and(|at| area.response.rect.contains(at))
            });
        if written.is_some() && (on_list || field.refocus) {
            written = None;
            field.refocus = true;
        }
        if cancelled {
            self.arrays.forget_reveal();
            self.close_field();
            return;
        }
        let Some(text) = written else { return };
        let unchanged = text == field.original.trim();
        let nothing = text.is_empty()
            && matches!(
                field.kind,
                FieldKind::Constant { held: false, .. } | FieldKind::NamedConstant { .. } | FieldKind::Element { .. } | FieldKind::AddElement { .. }
            );
        if unchanged || nothing {
            self.arrays.forget_reveal();
            self.close_field();
            return;
        }
        field.pending = true;
        field.error = None;
        // A new element goes after the last one of the drawing as it is now, which may have changed since the field opened.
        if let FieldKind::AddElement { array, place } = &mut field.kind
            && let Some(now) = frame.drawing.placed.iter().find(|node| node.name == *array).and_then(|node| node.array.as_ref())
        {
            *place = now.count;
            self.arrays.reveal(array, now.count);
        }
        input.intents.push(Intent::Field { kind: field.kind.clone(), text });
    }
}

/// The type of a terminal as the drawing writes it (`Mode`, `fn(f64) -> f64`), by its index in [`Drawing::types`]; empty
/// when `check` does not know it.
fn type_of(drawing: &Drawing, ty: Option<usize>) -> String {
    ty.and_then(|ty| drawing.types.get(ty)).cloned().unwrap_or_default()
}
