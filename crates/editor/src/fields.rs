//! The fields in place of the canvas (visual notation 2.6): a double-click on the name of a node, on a pill of a
//! constant, on a dot of a default or on a hole, F2, "Label…" of the context menu, and the template of a `string.format`
//! inserted. Enter, or a click elsewhere, writes what was typed (decision of the owner, 2026-11-17); Escape writes
//! nothing. A command that refuses leaves the field open, its text kept, a red border and the reason in a note beside it. Behind a
//! dialog, the field keeps its text, which only `Save` writes; a list in use once the dialog is closed keeps the keyboard, and
//! the field is written (ide.md 2, "Dialogs").
//!
//! A text, a number, a duration and the template of a `string.format` are edited in their box itself (notation 2.7,
//! "Editing in its box"; #778, #793): in its font, at the zoom of the canvas, a text without its quotes; the box grows to
//! the left as one types. Below the zoom where its text would be under [`LEAST_POINTS`] on the screen, the field opens
//! over the box instead.

use egui::{Pos2, Rect, Vec2};
use kit_i18n::{Said, says};
use labcraft_diagram::{Area, Drawing, Holds, InBox, Opening, Port, carry_started, style};

use crate::arrays;
use crate::select::Index;
use crate::sources::{self, Offers};
use crate::wiring::centre;
use crate::{Canvas, Frame, Input, Intent, Selection, fonts, paint_note_by_field};

/// What a field writes, and the command that the host sends for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FieldKind {
    /// `value.rename` of a value, or of a label (`#close`).
    Rename { value: String },
    /// `node.set_label` on the node that starts on `line`, which has no label yet.
    Label { line: u32 },
    /// `input.set_constant` on the input `to`, of the arm `arm` for a `yield`, with `replace`; an empty text clears the
    /// constant `held` (`input.clear_constant`), and does nothing on a dot or a hole, but for a text, `""`.
    Constant { to: String, arm: Option<String>, held: bool },
    /// `constant.set`: the value of the named constant `constant`, from its pill; an empty text writes nothing (#380).
    NamedConstant { constant: String },
    /// `input.set_constant` on the element `to` of an enlarged array (`k.1`), with `replace`; an empty text writes nothing,
    /// so that the array keeps no hole and stays a constant (notation 2.7, "Size").
    Element { to: String },
    /// `input.add_value` on the enlarged array `array`, then `input.set_constant` on its new element, at `place`, in one
    /// `commands.batch`: its `+` (notation 2.7, "Size"). Empty, it writes nothing, but for a text, `""`.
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
    /// `signature.set_default` of an input of the function; an empty field makes it required, but for a text, which it
    /// makes `""` (#778).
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
    /// What it opened with: Enter on it unchanged writes nothing, but in a text that holds nothing (#741).
    original: String,
    /// Its top-left corner, in units, and the node it follows.
    at: Pos2,
    placed: Option<usize>,
    /// Why the last command refused, shown beside it.
    error: Option<Said>,
    /// Written, and the answer not back yet.
    pending: bool,
    /// `Save` enters it at the next frame that shows it.
    entered: bool,
    focused: bool,
    /// For the source of an arm of an `events`, the list of sources under it (notation 2.6).
    pub(crate) offers: Option<Offers>,
    /// A row of that list wrote its name: the field takes the keyboard back, its cursor after the text.
    refocus: bool,
    /// A dialog came in front of the field, and no widget in front had the keyboard then: only `Save` writes the field until
    /// it is in front again, when it takes the keyboard back, with its `range`, or is written if a list in use has the keyboard.
    shut_out: bool,
    /// A list in use had the keyboard when the field was last drawn: it keeps it when the field closes.
    under_a_list: bool,
    /// The cursor and the selection of the field when it last had the keyboard: egui drops the selection of a text edit that
    /// has no keyboard.
    range: Option<egui::text::CCursorRange>,
    /// A text shown without its quotes, which the field writes back (#778).
    pub(crate) quotes: bool,
    /// The box of the constant that the field edits in place, when it has one (#778).
    pub(crate) boxed: Option<Boxed>,
}

impl Field {
    fn new(kind: FieldKind, text: String, at: Pos2, placed: Option<usize>) -> Field {
        Field {
            kind,
            original: text.clone(),
            text,
            at,
            placed,
            error: None,
            pending: false,
            entered: false,
            focused: false,
            offers: None,
            refocus: false,
            shut_out: false,
            under_a_list: false,
            range: None,
            quotes: false,
            boxed: None,
        }
    }

    /// The field of a constant that the file writes `literal`, of the type `ty` (#778): a text shows what is between its
    /// quotes, escapes kept, and in a box of several lines its line breaks as lines; `boxed`, its box, where it is edited
    /// in place, which the drawing gives a text and a number. A text with no value yet is one when its type is `string`;
    /// a template always is.
    pub(crate) fn constant(kind: FieldKind, literal: &str, ty: &str, at: Pos2, placed: Option<usize>, boxed: Option<Boxed>) -> Field {
        let quotes = literal.starts_with('"') || (literal.is_empty() && ty == "string") || matches!(kind, FieldKind::Template { .. });
        let text = if quotes { unquoted(literal) } else { literal.to_owned() };
        let mut field = Field::new(kind, text, at, placed);
        field.quotes = quotes;
        field.boxed = boxed;
        if field.lines() {
            field.text = broken(&field.text);
            field.original = field.text.clone();
        }
        field
    }

    /// A text of several lines: Enter makes a line, Ctrl+Enter writes (notation 2.7, "Size").
    pub(crate) fn lines(&self) -> bool {
        self.quotes && self.boxed.is_some_and(|boxed| boxed.lines)
    }
}

/// The box of a constant as a field edits in it (#778), in units, as the drawing lays it out ([`InBox`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Boxed {
    /// Where the drawing puts it, without the offset of its node.
    pub(crate) area: Rect,
    /// From its left edge to where its text starts, and from where its text ends to its right edge.
    pub(crate) lead: f32,
    pub(crate) trail: f32,
    /// The bar on the left of a text; 0 for another.
    pub(crate) bar: f32,
    /// Its outline and that bar, the ink of its family.
    pub(crate) token: &'static str,
    /// Its text on lines, enlarged (notation 2.7, "Size").
    pub(crate) lines: bool,
    /// Its text against its right edge, as a number in an array, else after the lead.
    pub(crate) right: bool,
    /// Its left side rounded, as wide as the lead: a number.
    pub(crate) rounded: bool,
}

/// The ink of the outline of a box edited that the drawing lays out none for: that of a hole would read as a refusal.
const NEUTRAL: &str = "ink.muted";

/// The box `area` of a constant, as a field edits in it, laid out by the drawing as `in_box`; without (a hole, a dot), a
/// padding on each side and a neutral outline.
pub(crate) fn boxed(area: Rect, in_box: Option<InBox>) -> Boxed {
    let unit = |hundredths: i64| hundredths as f32 / 100.0;
    match in_box {
        Some(InBox { lead, trail, bar, token, lines, right, rounded }) => {
            Boxed { area, lead: unit(lead), trail: unit(trail), bar: unit(bar), token, lines, right, rounded }
        }
        None => {
            let padding = unit(style::padding());
            Boxed { area, lead: padding, trail: padding, bar: 0.0, token: NEUTRAL, lines: false, right: false, rounded: false }
        }
    }
}

/// A text as a field of several lines shows it: each `\n` a line break; another escape kept as it is written.
pub(crate) fn broken(text: &str) -> String {
    let mut shown = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            shown.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => shown.push('\n'),
            Some(next) => {
                shown.push(c);
                shown.push(next);
            }
            None => shown.push(c),
        }
    }
    shown
}

/// A text typed in a field, as a string literal (spec 14.1, #778): a `"` that no `\` escapes gets one, and a line break
/// is written `\n` (`\r` for a carriage return); a `\` at its end, or before a line break, is one of the text.
pub fn quoted(text: &str) -> String {
    let mut literal = String::with_capacity(text.len() + 2);
    literal.push('"');
    let mut escaped = false;
    for c in text.chars() {
        if c == '\n' || c == '\r' {
            if escaped {
                literal.push('\\');
            }
            literal.push_str(if c == '\n' { "\\n" } else { "\\r" });
            escaped = false;
            continue;
        }
        if c == '"' && !escaped {
            literal.push('\\');
        }
        escaped = c == '\\' && !escaped;
        literal.push(c);
    }
    // A `\` at the end would escape the closing quote.
    if escaped {
        literal.push('\\');
    }
    literal.push('"');
    literal
}

/// What a paste of `text` writes in a text when all of it is a path of Windows (notation 2.7, "Editing in its box"): the
/// path alone, without the quotes that "Copy as path" puts around it, each `\` written `\\`; as it is when its `\` are all
/// doubled already, as a field shows them. `None` for any other text, which a paste leaves as it is.
pub(crate) fn pasted_path(text: &str) -> Option<String> {
    let text = text.trim();
    let path = text.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).unwrap_or(text);
    let single = path.replace(r"\\", r"\");
    if single.replace('\\', r"\\") == path && is_path(&single) {
        return Some(path.to_owned());
    }
    is_path(path).then(|| path.replace('\\', r"\\"))
}

/// The path of Windows that `text` is between quotes, as "Copy as path" copies it, for a field whose text has no escapes, as
/// those of the inspector: each `\` as it is, one for two when all are doubled. `None` for any other text.
pub fn path_between_quotes(text: &str) -> Option<String> {
    let path = text.trim().starts_with('"').then(|| pasted_path(text)).flatten()?;
    Some(path.replace(r"\\", r"\"))
}

/// The path of Windows that `text` is, as a paste writes it in a field that holds a value of the language, after `before`: a
/// text between its quotes, or what goes between those that `before` leaves open. `None` for any other text.
pub fn path_as_value(text: &str, before: &str) -> Option<String> {
    let path = pasted_path(text)?;
    let (mut open, mut escaped) = (false, false);
    for c in before.chars() {
        open ^= c == '"' && !escaped;
        escaped = c == '\\' && !escaped;
    }
    Some(if open { path } else { quoted(&path) })
}

/// Whether `text` is a full path of Windows: a letter, `:` and one `\`, or `\\`, a server, one `\` and a share, then no
/// character that a name cannot hold; `\\?\` may stand before a letter. Two `\` there are those of a text already escaped,
/// `C:\\data\n`, whose `\n` is a line break.
fn is_path(text: &str) -> bool {
    let text = text.strip_prefix(r"\\?\").unwrap_or(text);
    let names = if let Some(share) = text.strip_prefix(r"\\") {
        share.split_once('\\').filter(|(server, share)| !server.is_empty() && !share.is_empty()).map(|(_, share)| share)
    } else {
        text.strip_prefix(|drive: char| drive.is_ascii_alphabetic()).and_then(|rest| rest.strip_prefix(r":\"))
    };
    names.is_some_and(|names| !names.starts_with('\\') && !names.contains(|c: char| r#"<>:"|?*"#.contains(c) || c.is_control()))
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

/// The outputs of a node that give a value with a name, which `value.rename` changes.
pub fn values_of(drawing: &Drawing, placed: usize) -> impl Iterator<Item = &Port> {
    let given = move |port: &&Port| port.placed == Some(placed) && !port.input && !port.frame && !port.value.is_empty() && port.value != "_";
    drawing.ports.iter().filter(given)
}

/// The text of a template or of a text as the field shows it: between its quotes, which [`quoted`] writes back (decision
/// of the owner, 2026-11-17; #778), so that what one types over it is the text.
pub fn unquoted(literal: &str) -> String {
    let inner = literal.strip_prefix('"').and_then(|rest| rest.strip_suffix('"'));
    inner.unwrap_or(literal).to_owned()
}

/// Where a field opens on an input with no pill, from its terminal, in units.
const BESIDE: Vec2 = Vec2::new(24.0, 6.0);

/// Whether an input takes a constant from the canvas (notation 2.6), named, not `after:` nor the template of a
/// `string.format`: an input of a node; of a structure, what its body gives it (a `yield`, an `until`, a `next`, a
/// `collect`, a `last`) and the initial value of a carry (decision of the owner, 2026-12-20, #741), not what its header
/// reads.
pub(crate) fn takes_constant(drawing: &Drawing, port: &Port) -> bool {
    let Some(placed) = port.placed else { return false };
    let Some(node) = drawing.placed.get(placed) else { return false };
    port.input
        && !port.order
        && !port.name.is_empty()
        && port.never.is_empty()
        && (port.frame || node.holds.is_empty() || starts_a_carry(drawing, placed, port))
}

/// Whether the constant of an input can be taken away: where one can be written, and of an argument that the callee does not have, which
/// takes no other (notation 3.4).
pub(crate) fn gives_its_constant(drawing: &Drawing, port: &Port) -> bool {
    matches!(port.holds, Holds::Constant(_)) && (takes_constant(drawing, port) || port.is_no_input())
}

/// What Enter and a double-click say of the constant of an argument that the callee does not have (notation 3.4), which has nothing to
/// edit; none for another terminal.
pub(crate) fn no_input(drawing: &Drawing, port: &Port) -> Option<Said> {
    let placed = port.placed.filter(|_| port.is_no_input() && matches!(port.holds, Holds::Constant(_)))?;
    let node = drawing.placed.get(placed)?;
    Some(says!("`{node}` has no input `{input}`: Delete takes it away", node = &node.what, input = &port.caption))
}

/// Whether the input `port` of the structure `placed` is the initial value of a carry: its body has that carry.
fn starts_a_carry(drawing: &Drawing, placed: usize, port: &Port) -> bool {
    carry_started(drawing, placed, port).next().is_some()
}

/// Whether a drag takes the constant of an input off its terminal (notation 2.7, "Moving"), or a wire from its dot: that
/// of a node only.
pub(crate) fn lifts_constant(drawing: &Drawing, port: &Port) -> bool {
    let of_a_node = port.placed.and_then(|placed| drawing.placed.get(placed)).is_some_and(|node| node.holds.is_empty());
    !port.frame && of_a_node && takes_constant(drawing, port)
}

/// The arm of the `yield` that `port` is, as a command takes it; none for another terminal.
pub(crate) fn arm_of(port: &Port) -> Option<String> {
    (!port.arm.is_empty()).then(|| port.arm.clone())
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
        Holds::Constant(_) if is_cut(port) => None,
        Holds::Constant(_) => Some((true, port.literal.clone())),
        Holds::Default(text) => Some((false, text.clone())),
        Holds::Hole | Holds::Wire | Holds::Missing => Some((false, String::new())),
        Holds::Nothing => None,
    }
}

/// Whether `port` holds a constant too long for a field (`LITERAL_BYTES`), whose text the drawing does not give.
pub(crate) fn is_cut(port: &Port) -> bool {
    matches!(port.holds, Holds::Constant(_)) && port.literal.is_empty()
}

/// What the canvas says of a constant too long for a field.
pub(crate) fn cut_constant_why() -> Said {
    says!("This constant is too long to edit here: edit it in the view {view}", view = says!("Text"))
}

/// A box of a drawing, in units.
pub(crate) fn units((x, y, width, height): Area) -> Rect {
    Rect::from_min_size(Pos2::new(x as f32, y as f32) / 100.0, Vec2::new(width as f32, height as f32) / 100.0)
}

/// The box of what `port` holds, a constant or a hole (`?`, notation 2.5), where the drawing puts it, moved by `offset`.
fn box_of(port: &Port, offset: Vec2) -> Option<Rect> {
    port.constant.filter(|_| matches!(port.holds, Holds::Constant(_) | Holds::Hole | Holds::Missing)).map(|area| units(area).translate(offset))
}

/// Where the constant of `port` would stand, in units, when it holds none yet (a dot, a wire, nothing): a box of one
/// line, as wide as two are high, its right edge [`DOT_GAP`] left of the terminal (#778).
fn box_or_dot(port: &Port) -> Rect {
    box_of(port, Vec2::ZERO).unwrap_or_else(|| {
        let height = style::constant_height() as f32 / 100.0;
        let point = centre(port);
        Rect::from_min_max(Pos2::new(point.x - DOT_GAP - 2.0 * height, point.y - height / 2.0), Pos2::new(point.x - DOT_GAP, point.y + height / 2.0))
    })
}

/// From the right edge of a box that has no constant yet to the centre of its terminal, in units.
const DOT_GAP: f32 = 8.0;

/// The box a field of `port` edits in (#778): that of its constant when the drawing lays one out for a field, its hole,
/// or where its constant will stand; none for another constant (a record, a list), whose field opens over it.
fn box_for(port: &Port) -> Option<Boxed> {
    match port.holds {
        Holds::Constant(_) => Some(boxed(box_of(port, Vec2::ZERO)?, Some(port.in_box?))),
        _ => Some(boxed(box_or_dot(port), None)),
    }
}

/// The box of the default of the input of the function `port` (#778), where the drawing lays one out for a field.
fn box_of_default(port: &Port) -> Option<Boxed> {
    Some(boxed(units(port.constant?), Some(port.in_box?)))
}

/// How near the terminal of an input a double-click reaches it, in units.
pub(crate) const INPUT_REACH: f32 = 6.0;

/// An input of a node under `unit` that a field edits, with the text it opens with as the file writes it, where, its
/// port, by its index in [`Drawing::ports`], and the box it is edited in (notation 2.6): a constant or a hole, by the
/// box of that input (two boxes may show the same text), else the dot of a default, a hole or an input that holds
/// nothing near its terminal; the template of a `string.format`, in its box as a text (#793). For a structure, in the
/// arms that `visible` shows.
pub(crate) fn input_under(
    drawing: &Drawing,
    placed: usize,
    unit: Pos2,
    offset: Vec2,
    reach: f32,
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<(FieldKind, String, Pos2, usize, Option<Boxed>)> {
    let mut near: Option<(f32, FieldKind, String, Pos2, usize, Option<Boxed>)> = None;
    for (index, port) in
        drawing.ports.iter().enumerate().filter(|(_, port)| port.placed == Some(placed) && port.input && !port.order && !port.name.is_empty())
    {
        // A wire is selected, not edited. An input that holds nothing opens the field of "Constant…", empty, where the
        // node takes a constant (#380).
        if port.holds == Holds::Wire || !visible(port.within) || ((port.frame || port.holds == Holds::Missing) && !takes_constant(drawing, port)) {
            continue;
        }
        let Some((held, opens_with)) = opening(port) else { continue };
        let point = centre(port) + offset;
        let pill = box_of(port, offset);
        let distance = match pill {
            Some(rect) if rect.expand(2.0).contains(unit) => 0.0,
            // The whole square on the edge of a structure stands for its terminals (notation 5).
            _ => crate::wiring::distance(port, unit - offset),
        };
        if distance > reach || near.as_ref().is_some_and(|(best, ..)| *best <= distance) {
            continue;
        }
        let at = pill.map_or(point - BESIDE, |rect| rect.min) - offset;
        // Another input that takes no wire (an argument that no field names, an element) has no field here.
        let kind = if port.never.is_empty() {
            FieldKind::Constant { to: port.name.clone(), arm: arm_of(port), held }
        } else if port.is_template() {
            let Some(found) = drawing.placed.get(placed).filter(|found| !found.name.is_empty()) else { continue };
            FieldKind::Template { node: found.name.clone() }
        } else {
            continue;
        };
        let boxed = box_for(port);
        near = Some((distance, kind, opens_with, at, index, boxed));
    }
    near.map(|(_, kind, text, at, port, boxed)| (kind, text, at, port, boxed))
}

/// The box of an inline constant of a node under `unit`, which a drag takes off its terminal (notation 2.7): its input,
/// by its index in [`Drawing::ports`], and its box in units, of whichever shape (2.7).
pub(crate) fn pill_under(drawing: &Drawing, unit: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<(usize, Rect)> {
    held_under(drawing, unit, &|port| matches!(opening(port), Some((true, _))) && visible(port.within) && lifts_constant(drawing, port))
}

/// As [`pill_under`], on a structure too, and on an argument that the callee does not have: what a click gives the focus to.
pub(crate) fn constant_under(drawing: &Drawing, unit: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<(usize, Rect)> {
    boxed_under(drawing, unit, &|port| gives_its_constant(drawing, port) && matches!(opening(port), Some((true, _))) && visible(port.within))
}

/// As [`constant_under`], the box of a hole too, of an input that takes a constant: what a double-click and a right-click take.
pub(crate) fn box_under(drawing: &Drawing, unit: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<(usize, Rect)> {
    held_under(drawing, unit, &|port| opening(port).is_some() && visible(port.within))
}

/// The node named `node` and the port of its template, for a `string.format`.
fn template_of<'d>(drawing: &'d Drawing, node: &str) -> Option<(usize, &'d Port)> {
    let placed = drawing.placed.iter().position(|found| found.name == node)?;
    drawing.ports.iter().find(|port| port.placed == Some(placed) && port.is_template()).map(|port| (placed, port))
}

/// The box of the template of a `string.format` under `unit`, which a double-click edits in it (notation 2.6; #793): its
/// input takes no constant from the canvas, the template being text of the call, so [`box_under`] does not see it.
pub(crate) fn template_under(drawing: &Drawing, unit: Pos2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<(usize, Rect)> {
    boxed_under(drawing, unit, &|port| port.is_template() && visible(port.within))
}

/// The box under `unit` of what an input that takes a constant holds, of those that `taken` says.
fn held_under(drawing: &Drawing, unit: Pos2, taken: &dyn Fn(&Port) -> bool) -> Option<(usize, Rect)> {
    boxed_under(drawing, unit, &|port| takes_constant(drawing, port) && taken(port))
}

/// The box under `unit` of what a terminal holds, of those that `taken` says.
fn boxed_under(drawing: &Drawing, unit: Pos2, taken: &dyn Fn(&Port) -> bool) -> Option<(usize, Rect)> {
    drawing.ports.iter().enumerate().find_map(|(index, port)| {
        let found = box_of(port, Vec2::ZERO).filter(|found| found.expand(2.0).contains(unit))?;
        taken(port).then_some((index, found))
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
    Some((FieldKind::Constant { to: port.name.clone(), arm: arm_of(port), held }, text, at, placed))
}

/// The label of a node, `#close`, when it has one.
fn label_of(drawing: &Drawing, placed: usize) -> Option<String> {
    drawing.placed.get(placed).map(|found| found.label.clone()).filter(|label| !label.is_empty())
}

impl Canvas {
    /// Whether a field is open: the keys of the canvas leave it the keyboard.
    pub fn field_open(&self) -> bool {
        self.field.is_some()
    }

    /// The command of the field refused: it stays open, with the message (decision of the owner, 2026-11-17).
    pub fn field_refused(&mut self, message: Said) {
        if let Some(field) = &mut self.field {
            field.pending = false;
            field.focused = false;
            field.error = Some(message);
        }
    }

    /// The command of the field is done: the canvas takes the keyboard back, from a list in use once that list is closed
    /// ([`Canvas::list_closed`]).
    pub fn close_field(&mut self) {
        let Some(field) = self.field.take() else { return };
        if field.under_a_list {
            self.after_list = true;
        } else {
            self.refocus = true;
        }
    }

    /// A list over the canvas is closed: the canvas takes the keyboard back if a field closed under the list, or once a field
    /// whose answer is not back yet does.
    pub fn list_closed(&mut self) {
        self.refocus |= std::mem::take(&mut self.after_list);
        if let Some(field) = &mut self.field {
            field.under_a_list = false;
        }
    }

    /// `Save` (ide.md 2): the field open is entered at the next frame that shows it, with what is typed by then, as Enter
    /// enters it, or Ctrl+Enter one of several lines; `false` takes that back, when no frame showed it.
    pub fn enter_field(&mut self, enter: bool) {
        if let Some(field) = &mut self.field {
            field.entered = enter && !field.pending;
        }
    }

    /// The field is done, and what it opens takes the keyboard: the list of types of a new terminal (#827).
    pub fn hand_field_over(&mut self) {
        self.field = None;
    }

    /// A field holds a text typed and not written yet: changed from what it opened with, or written and its answer not
    /// back. Open and unchanged, it holds nothing (the gesture lock, architecture 12.5).
    pub fn typing(&self) -> bool {
        self.field.as_ref().is_some_and(|field| {
            // A text is written with its spaces (#778).
            field.pending || if field.quotes { field.text != field.original } else { field.text.trim() != field.original.trim() }
        })
    }

    /// The field open is about to be entered ([`Canvas::enter_field`]).
    pub fn entering(&self) -> bool {
        self.field.as_ref().is_some_and(|field| field.entered)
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
        self.edit_node_name(placed)
    }

    /// "Rename…" (notation 2.6): the name of the first value that the node `placed` gives; its label when it gives none.
    pub(crate) fn edit_node_name(&mut self, placed: usize) -> bool {
        if self.waiting() {
            return false;
        }
        let Some(drawing) = self.drawing.clone() else { return false };
        if let Some(value) = values_of(&drawing, placed).next().map(|port| port.value.clone()) {
            let at = drawing.placed.get(placed).and_then(|found| found.name_box).map(|area| units(area).min);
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
                let at = found.label_box.map_or(above, |area| units(area).min);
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
        let Some(port) = drawing.ports.get(port) else { return false };
        match (port.opening, type_of(drawing, port.ty)) {
            (Opening::List | Opening::Toggle(_), ty) if !ty.is_empty() => {
                let at = self.screen_of(at + frame.offset_of(Some(placed)));
                intents.push(Intent::PickConstant { kind, ty, category: false, current: text, at: Some(at) });
            }
            (_, ty) => self.field = Some(Field::constant(kind, &text, &ty, at, Some(placed), box_for(port))),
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

    /// "Default…" of an input of the function `port` (notation 2.4): the field of its default `text`, `kind`, in its box
    /// as a double-click opens it (#778), else at `at`.
    pub(crate) fn edit_default(&mut self, drawing: &Drawing, port: usize, kind: FieldKind, text: String, at: Pos2) -> bool {
        if self.waiting() {
            return false;
        }
        let port = drawing.ports.get(port);
        let ty = type_of(drawing, port.and_then(|port| port.ty));
        let boxed = port.and_then(box_of_default);
        self.field = Some(Field::constant(kind, &text, &ty, at, None, boxed));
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

    /// The template field of a `string.format` that quick insertion added, open as it arrives (notation 2.6), in its box
    /// (#793). False while the drawing does not hold it yet.
    pub fn edit_template(&mut self, node: &str) -> bool {
        if self.waiting() {
            return false;
        }
        let Some(drawing) = self.drawing.clone() else { return false };
        let Some((placed, port)) = template_of(&drawing, node) else { return false };
        let literal = match &port.holds {
            Holds::Constant(_) if is_cut(port) => return false,
            Holds::Constant(_) => port.literal.clone(),
            _ => "\"\"".to_owned(),
        };
        let at = box_of(port, Vec2::ZERO).map_or_else(|| self.corner_of(&drawing, placed), |pill| pill.min);
        self.field = Some(Field::constant(FieldKind::Template { node: node.to_owned() }, &literal, "", at, Some(placed), box_for(port)));
        true
    }

    /// The field of the value of the named constant `name`, open once the drawing holds it: `false` until then.
    pub fn edit_constant(&mut self, name: &str) -> bool {
        if self.waiting() {
            return false;
        }
        let Some(drawing) = self.drawing.clone() else { return false };
        let Some(placed) = constant_named(&drawing, name) else { return false };
        let Some(node) = drawing.placed.get(placed) else { return false };
        let Some(pill) = node.constant.map(units) else { return false };
        let kind = FieldKind::NamedConstant { constant: name.to_owned() };
        let ty = drawing.ports.iter().find(|port| port.placed == Some(placed) && !port.input).and_then(|port| port.ty);
        let line = node.in_box.map(|in_box| boxed(pill, Some(in_box)));
        let ty = type_of(&drawing, ty);
        self.field = Some(Field::constant(kind, &node.literal, &ty, pill.min, Some(placed), line));
        true
    }

    /// Where the list of the values of the named constant `name` opens, on the screen: `None` until the drawing holds
    /// it.
    pub fn constant_list_at(&self, name: &str) -> Option<Pos2> {
        constant_named(self.drawing.as_ref()?, name)?;
        self.selection_screen(&Selection { nodes: vec![name.to_owned()], ..Selection::default() })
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
            let port = port.and_then(|port| drawing.ports.get(port));
            let shaped = port.map(|port| (port.opening, type_of(&drawing, port.ty)));
            // The box of a default, edited in place (#778).
            let boxed = port.and_then(box_of_default);
            self.open_constant(kind, text, at, None, shaped, boxed, intents);
            return true;
        }
        // The category of an `errors.make` or an `errors.raise_if`: the list of the categories (notation 2.7).
        let category = drawing.placed.iter().enumerate().find_map(|(index, node)| {
            let category = node.category.as_ref()?;
            let inside = units(category.area).translate(frame.offset_of(Some(index))).expand(2.0).contains(unit);
            (inside && self.index.node_shown(index, &|within| frame.visible(within))).then_some(category)
        });
        if let Some(category) = category {
            let kind = FieldKind::Constant { to: category.to.clone(), arm: None, held: true };
            intents.push(Intent::PickConstant { kind, ty: String::new(), category: true, current: category.text.clone(), at: None });
            return true;
        }
        let still = frame.offsets.is_none();
        let visible = |within: Option<usize>| frame.visible(within);
        // An argument that the callee does not have: nothing to edit, and why (notation 3.4).
        let lost = still.then(|| constant_under(&drawing, unit, &visible)).flatten();
        if let Some(why) = lost.and_then(|(port, _)| no_input(&drawing, drawing.ports.get(port)?)) {
            intents.push(Intent::Say(why));
            return true;
        }
        let pill = still
            .then(|| box_under(&drawing, unit, &visible).or_else(|| template_under(&drawing, unit, &visible)))
            .flatten()
            .and_then(|(port, _)| drawing.ports.get(port));
        let coarse = self.viewport.zoom < labcraft_diagram::style::factor(labcraft_diagram::style::coarse_zoom());
        // The box of a constant on the edge of a body, before the node there: that of a `next` is one of the body.
        let Some(placed) = pill
            .filter(|port| port.frame)
            .and_then(|port| port.placed)
            .or(frame.hovered)
            .or_else(|| {
                drawing.ports.iter().filter(|port| port.input && frame.visible(port.within)).find_map(|port| {
                    let at = centre(port) + frame.offset_of(port.placed);
                    (at.distance(unit) <= 8.0).then_some(port.placed).flatten()
                })
            })
            .or_else(|| {
                // Anywhere on the pill of a constant or on a hole, which lies outside the box of its node (#351); not
                // while nodes glide, where the pills are drawn away from their place in the drawing.
                pill.and_then(|port| port.placed)
            })
            .or_else(|| {
                // On its label, above or below its box; not at the coarse zoom, which does not draw it.
                drawing.placed.iter().enumerate().filter(|_| !coarse).find_map(|(index, node)| {
                    let label = units(node.label_box?).translate(frame.offset_of(Some(index))).expand(2.0);
                    (label.contains(unit) && self.index.node_shown(index, &visible)).then_some(index)
                })
            })
        else {
            return false;
        };
        let offset = frame.offset_of(Some(placed));
        // An input: a pill of a constant, a dot of a default, a hole; the template of a `string.format`.
        // Below `zoom.names`, in the box of its node, a terminal is reached by its dot or its box alone (notation 2.6).
        let input = crate::reach_on_a_node(&drawing, &self.index, unit, self.viewport.zoom, &visible, INPUT_REACH)
            .and_then(|reach| input_under(&drawing, placed, unit, offset, reach, &visible));
        if let Some((kind, text, at, port, boxed)) = input {
            let shaped = drawing.ports.get(port).map(|port| (port.opening, type_of(&drawing, port.ty)));
            self.open_constant(kind, text, at, Some(placed), shaped, boxed, intents);
            return true;
        }
        // The scroll bar of an enlarged array opens no field: two clicks on its track move its lines twice. Not at the coarse
        // zoom, which does not draw it.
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
            let area = units(self.arrays.element_area(node, place).unwrap_or(element.area));
            let to = format!("{}.{place}", node.name);
            let shaped = Some((element.opening, array.element_ty.clone()));
            // Its line of the box, one line high (#778).
            let line = array.in_box.map(|in_box| boxed(area, Some(in_box)));
            self.open_constant(FieldKind::Element { to }, element.literal.clone(), area.min, Some(placed), shaped, line, intents);
            return true;
        }
        // The pill of a named constant: its value (#380).
        if let Some(node) = drawing.placed.get(placed).filter(|node| !node.literal.is_empty() && !node.name.is_empty())
            && let Some(pill) = node.constant.map(units).filter(|pill| pill.translate(offset).expand(2.0).contains(unit))
        {
            let kind = FieldKind::NamedConstant { constant: node.name.clone() };
            // Its type, that of its output.
            let ty = drawing.ports.iter().find(|port| port.placed == Some(placed) && !port.input).and_then(|port| port.ty);
            let shaped = Some((node.opening, type_of(&drawing, ty)));
            self.open_constant(
                kind,
                node.literal.clone(),
                pill.min,
                Some(placed),
                shaped,
                node.in_box.map(|in_box| boxed(pill, Some(in_box))),
                intents,
            );
            return true;
        }
        // The label of the node, and the name of the value it gives.
        let Some(node) = drawing.placed.get(placed) else { return false };
        let under = |area: Option<Area>| area.map(units).filter(|area| area.translate(offset).expand(2.0).contains(unit));
        let named = match under(node.label_box) {
            Some(area) => label_of(&drawing, placed).map(|label| (label, area)),
            None => under(node.name_box).and_then(|area| Some((values_of(&drawing, placed).next()?.value.clone(), area))),
        };
        if let Some((value, area)) = named {
            self.field = Some(Field::new(FieldKind::Rename { value: value.clone() }, value, area.min, Some(placed)));
            return true;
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
            _ => self.field = Some(Field::constant(kind, "", &array.element_ty, units(array.plus).min, Some(placed), None)),
        }
    }

    /// What a double-click on a constant does, by its shape (notation 2.7), `shaped` giving it with its type: a boolean
    /// changes, a box with an arrow asks for the list of its values, any other opens the field of `kind`, in `boxed` when
    /// it has a box (#778). Without a constant (a dot, a hole, nothing), `shaped` is of its type: the list for what is
    /// picked, a boolean among them, the field for the rest.
    #[expect(clippy::too_many_arguments, reason = "what a field of a constant opens with")]
    fn open_constant(
        &mut self,
        kind: FieldKind,
        text: String,
        at: Pos2,
        placed: Option<usize>,
        shaped: Option<(Opening, String)>,
        boxed: Option<Boxed>,
        intents: &mut Vec<Intent>,
    ) {
        let ty = match shaped {
            Some((Opening::Toggle(on), _)) => return intents.push(Intent::Write { kind, text: (!on).to_string() }),
            // A type that `check` does not know has no list: its field.
            Some((Opening::List, ty)) if !ty.is_empty() => {
                return intents.push(Intent::PickConstant { kind, ty, category: false, current: text, at: None });
            }
            Some((_, ty)) => ty,
            None => String::new(),
        };
        self.field = Some(Field::constant(kind, &text, &ty, at, placed, boxed));
    }

    /// The field: in the box of its constant when its text is large enough to read there (#778), else over the canvas.
    /// Enter or a click elsewhere writes, Escape closes; in a field of several lines, Enter makes a line and Ctrl+Enter
    /// writes.
    pub(crate) fn show_field(&mut self, frame: &Frame, input: &mut Input) {
        let Some(field) = &mut self.field else { return };
        let zoom = self.viewport.zoom;
        let origin = self.viewport.origin;
        let offset = frame.offset_of(field.placed);
        // A row of the list of sources chosen with the arrows: Enter writes its name, and the field keeps the keyboard. The
        // field of a source has no box, so `over_the_canvas` draws the list. While another list is in use, the
        // keys are that list's.
        let own = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(OVER_THE_CANVAS));
        if !field.pending
            && !under_a_list(&frame.ctx, own)
            && let Some(offers) = &mut field.offers
            && offers.keys(&frame.ctx, OVER_THE_CANVAS, &mut field.text)
        {
            field.refocus = true;
        }
        let screen = |unit: Pos2| frame.rect.min + (unit.to_vec2() + offset - origin) * zoom;
        let in_box = field.boxed.filter(|_| zoom * style::medium() as f32 / 100.0 >= LEAST_POINTS);
        let (did, area) = match in_box {
            Some(boxed) => in_its_box(field, frame, &boxed, (screen(boxed.area.min), screen(boxed.area.max)), zoom),
            None => over_the_canvas(field, frame, screen(field.at)),
        };
        let (mut written, enter) = match did {
            Did::Cancelled => {
                self.arrays.forget_reveal();
                self.close_field();
                return;
            }
            Did::Wrote { text, enter } => (Some(text), enter),
            Did::Nothing => (None, false),
        };
        // A press on the list takes the focus from the text: it writes nothing, and the field takes it back. A pointer that
        // only rests there is no press: Enter still writes.
        let on_list = field.offers.is_some()
            && frame.ctx.input(|keys| {
                (keys.pointer.any_pressed() || keys.pointer.any_released()) && keys.pointer.interact_pos().is_some_and(|at| area.contains(at))
            });
        if written.is_some() && (on_list || field.refocus) {
            written = None;
            field.refocus = true;
        }
        let Some(text) = written else { return };
        // A text is written as it is typed, its spaces kept (#778).
        let (text, original) = if field.quotes { (text, field.original.as_str()) } else { (text.trim().to_owned(), field.original.trim()) };
        // Enter in a text that holds nothing gives it the text `""` (decision of the owner, 2026-12-19, #741): an input as
        // the drawing has it now, which an agent may have wired since the field opened, or a new element.
        let gives_a_text = enter
            && field.quotes
            && match &field.kind {
                FieldKind::Constant { to, arm, held: false } => frame.drawing.ports.iter().any(|port| {
                    port.input
                        && port.name == *to
                        && port.arm == arm.as_deref().unwrap_or_default()
                        && matches!(port.holds, Holds::Hole | Holds::Missing)
                }),
                FieldKind::AddElement { .. } => true,
                // A template that is a hole, `string.format(?)` (#793).
                FieldKind::Template { node } => {
                    template_of(&frame.drawing, node).is_some_and(|(_, port)| matches!(port.holds, Holds::Hole | Holds::Missing))
                }
                _ => false,
            };
        let unchanged = text == original && !gives_a_text;
        // An empty text is the text `""`; an empty number writes nothing where nothing is to clear (decision of the
        // owner, 2026-12-19).
        let nothing = text.is_empty()
            && !field.quotes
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
        let text = if field.quotes { quoted(&text) } else { text };
        input.intents.push(Intent::Field { kind: field.kind.clone(), text });
    }
}

/// Below this size of its text on the screen, in points, a constant is not edited in its box: the field opens over it
/// (#778, decision of the owner, 2026-12-19).
pub(crate) const LEAST_POINTS: f32 = 10.0;

/// What a text edit did on a frame.
enum Did {
    Nothing,
    /// The edit ended: its text, to write, and whether Enter, Ctrl+Enter or `Save` ended it, not a click elsewhere or Tab.
    Wrote {
        text: String,
        enter: bool,
    },
    /// Escape.
    Cancelled,
}

/// The layer of the widget that has the keyboard.
fn keyed_layer(ctx: &egui::Context) -> Option<egui::LayerId> {
    let keyed = ctx.memory(|memory| memory.focused())?;
    ctx.read_response(keyed).map(|widget| widget.layer_id)
}

/// Whether a list open over the window has the keyboard, and not the field of the layer `own`: a widget of another area, on a
/// layer no lower. The canvas and the panels are lower: the field takes the keyboard from them.
fn under_a_list(ctx: &egui::Context, own: egui::LayerId) -> bool {
    keyed_layer(ctx).is_some_and(|layer| layer != own && layer.order >= own.order)
}

/// Writes a path of Windows pasted in the text of `field`, which has the keyboard, as [`pasted_path`] gives it. One undo gives
/// back the text before that paste: egui keeps what was typed less than a second before it in the same step.
fn paste_path(ui: &egui::Ui, field: &Field) {
    let pasted = ui.input_mut(|input| {
        let mut pasted = false;
        for event in &mut input.events {
            if let egui::Event::Paste(text) = event
                && let Some(path) = pasted_path(text)
            {
                *text = path;
                pasted = true;
            }
        }
        pasted
    });
    if pasted
        && let Some(id) = ui.memory(|memory| memory.focused())
        && let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), id)
    {
        let mut undoer = state.undoer();
        undoer.add_undo(&(field.range.unwrap_or_default(), field.text.clone()));
        state.set_undoer(undoer);
        state.store(ui.ctx(), id);
    }
}

/// The text edit of `field`, of one line or several, `styled`, and what it did: the text written when it lost the
/// keyboard, or Escape. The first time, it takes the keyboard, all of its text selected (decision of the owner,
/// 2026-11-17); after a source chosen, the cursor at its end, for `(x)`. It takes no keyboard from a dialog, and the
/// keyboard lost to a dialog ends no edit: once the dialog is closed, the cursor and the selection are as they were. A list
/// opened in front of the dialog, and in use then, keeps the keyboard, and ends the edit as a click elsewhere does; refused, the
/// field has the keyboard once the list is closed. The command palette, whose search takes the keyboard, ends the edit.
fn text_edit(
    ui: &mut egui::Ui,
    field: &mut Field,
    layouter: Option<&mut Layouter<'_>>,
    styled: impl for<'t> FnOnce(egui::TextEdit<'t>) -> egui::TextEdit<'t>,
) -> Did {
    let front = sources::in_front(ui.ctx(), ui.layer_id());
    // Ctrl+Enter writes a field of several lines, before its text edit takes it for a line.
    let ctrl_enter = front
        && field.lines()
        && field.focused
        && !field.pending
        && ui.input_mut(|keys| keys.consume_key(egui::Modifiers::COMMAND, egui::Key::Enter));
    // Before its text edit takes the paste; a paste for a widget elsewhere stays as it is.
    if field.quotes && keyed_layer(ui.ctx()) == Some(ui.layer_id()) {
        paste_path(ui, field);
    }
    let edit = if field.lines() { egui::TextEdit::multiline(&mut field.text).desired_rows(1) } else { egui::TextEdit::singleline(&mut field.text) };
    let edit = match layouter {
        Some(layouter) => edit.layouter(layouter),
        None => edit,
    };
    let output = styled(edit.interactive(!field.pending)).show(ui);
    let response = output.response;
    // Not the range of `output.state`, which has lost the selection in a frame without the keyboard; `cursor_range` is `None` there.
    field.range = output.cursor_range.or(field.range);
    field.under_a_list = front && under_a_list(ui.ctx(), ui.layer_id());
    let left_to_a_list = field.shut_out && field.under_a_list;
    // A field just opened takes the keyboard from whatever has it, the list that opened it included.
    let opens = !field.focused && (field.error.is_none() || !field.under_a_list);
    if left_to_a_list {
        field.shut_out = false;
        field.refocus = false;
    } else if front && (opens || field.refocus || field.shut_out) {
        // With its filter at once: the arrows that choose a row, pressed on the next frame, must not move the focus onto
        // the rows, which the text edit locks only from the frame after.
        ui.memory_mut(|memory| memory.request_focus_with_filter(response.id, sources::ARROWS));
        let end = egui::text::CCursor::new(field.text.chars().count());
        if field.refocus {
            field.range = Some(egui::text::CCursorRange::one(end));
        } else if !field.focused {
            field.range = Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), end));
        }
        let mut state = output.state;
        state.cursor.set_char_range(field.range);
        state.store(ui.ctx(), response.id);
        field.focused = true;
        field.refocus = false;
        field.shut_out = false;
    } else if !front {
        // Tab in the frame after a dialog comes gives the keyboard to a widget behind the dialog, which loses it at once: that
        // widget took nothing from the field.
        let taken = keyed_layer(ui.ctx()).is_some_and(|layer| sources::in_front(ui.ctx(), layer));
        field.shut_out |= !taken;
    }
    let entered = std::mem::take(&mut field.entered);
    if entered {
        response.surrender_focus();
        // `Save` writes a source chosen in the list too, whose field still waits behind a dialog for the keyboard.
        field.refocus = false;
    }
    let ended = entered || ctrl_enter;
    if left_to_a_list && !field.pending {
        // Enter and Escape in this frame are for the list.
        return Did::Wrote { text: field.text.clone(), enter: ended };
    }
    if (ended || (response.lost_focus() && !field.shut_out)) && !field.pending {
        if ui.input(|keys| keys.key_pressed(egui::Key::Escape)) {
            return Did::Cancelled;
        }
        // Not the repeat of the Enter that opened the field, held down.
        let enter = |event: &egui::Event| matches!(event, egui::Event::Key { key: egui::Key::Enter, pressed: true, repeat: false, .. });
        return Did::Wrote { text: field.text.clone(), enter: ended || ui.input(|keys| keys.events.iter().any(enter)) };
    }
    Did::Nothing
}

/// How a text edit lays out its text, as [`egui::TextEdit::layouter`] takes it.
type Layouter<'l> = dyn FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley> + 'l;

/// `galley` with its rows `step` apart, as the lines of a box are: egui rounds the height of each row to the pixel, which
/// at a zoom that is not whole would add up, line after line (#794).
fn stepped(mut galley: std::sync::Arc<egui::Galley>, step: f32) -> std::sync::Arc<egui::Galley> {
    let laid = std::sync::Arc::make_mut(&mut galley);
    let first = laid.rows.first().map_or(0.0, |row| row.pos.y);
    for (index, row) in laid.rows.iter_mut().enumerate() {
        row.pos.y = first + step * index as f32;
    }
    let bottom = first + step * laid.rows.len() as f32;
    laid.mesh_bounds.max.y += bottom - laid.rect.max.y;
    laid.rect.max.y = bottom;
    galley
}

/// The field in the box of its constant, `(min, max)` on the screen (#778): its text in the font of the box, at the zoom
/// of the canvas; the box shows all of it and grows to the left, its right edge where it was, and down for a text of
/// several lines, whose lines stand where the box draws them and never wrap (#794). A refusal outlines it in
/// `mark.invalid`, the reason in a note beside it. What it did, and where it is.
fn in_its_box(field: &mut Field, frame: &Frame, boxed: &Boxed, (min, max): (Pos2, Pos2), zoom: f32) -> (Did, Rect) {
    let ctx = &frame.ctx;
    let points = style::medium() as f32 / 100.0 * zoom;
    let family = if fonts::has_family(ctx) { fonts::family() } else { egui::FontFamily::Monospace };
    let font = egui::FontId::new(points, family);
    let ink = frame.theme.color("pill.text");
    let red = frame.theme.color("mark.invalid");
    // A text of several lines: a line of the box a row, never wrapped, only a line break makes one (notation 2.7, "Size").
    let step = field.lines().then(|| labcraft_diagram::LINE as f32 / 100.0 * zoom);
    let format = egui::TextFormat { font_id: font.clone(), color: ink, line_height: step, ..egui::TextFormat::default() };
    let lay = |text: String| {
        let mut job = egui::text::LayoutJob::single_section(text, format.clone());
        job.wrap.max_width = f32::INFINITY;
        let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        match step {
            Some(step) => stepped(galley, step),
            None => galley,
        }
    };
    // What it shows, measured: an empty field keeps the place of a character, and the cursor its own.
    let shown = if field.text.is_empty() { " ".to_owned() } else { field.text.clone() };
    let galley = lay(shown);
    let text = galley.size();
    // The cursor after the last character, drawn over the padding.
    let cursor = Vec2::new((points * 0.15).max(1.0), 0.0);
    let row = galley.rows.first().map_or(points * 1.2, |row| row.size.y);
    let (lead, trail) = (boxed.lead * zoom, boxed.trail * zoom);
    let (top, height) = if step.is_some() {
        // Its first baseline on that of the first line of the box, the next ones a line of the box apart.
        let baseline = labcraft_diagram::first_baseline() as f32 / 100.0 * zoom;
        // Where a baseline is in its row, from a character of the font of the box: the first of the text may be empty,
        // or of a fallback font placed otherwise.
        let probe = lay("x".to_owned());
        let in_row = probe.rows.first().and_then(|row| Some(row.pos.y + row.row.glyphs.first()?.pos.y)).unwrap_or(row / 2.0);
        let top = min.y + baseline - in_row;
        (top, (max.y - min.y).max(top - min.y + text.y))
    } else {
        // Its line on the middle of a box of one line, where the terminal is.
        let top = min.y + style::constant_height() as f32 / 100.0 * zoom / 2.0 - row / 2.0;
        (top, (max.y - min.y).max(top - min.y + text.y + (top - min.y)))
    };
    let width = (max.x - min.x).max(lead + text.x + trail);
    let rect = Rect::from_min_max(Pos2::new(max.x - width, min.y), Pos2::new(max.x, min.y + height));
    let outline = if field.error.is_some() { red } else { frame.theme.color(boxed.token) };
    let stroke = egui::Stroke::new((style::outline() as f32 / 100.0 * zoom).max(1.0), outline);
    let mut did = Did::Nothing;
    egui::Area::new(egui::Id::unique("labcraft-field-in-its-box")).order(egui::Order::Foreground).fixed_pos(rect.min).constrain(false).show(
        ctx,
        |ui| {
            // A number keeps its left side rounded, as the drawing rounds it.
            let round = if boxed.rounded { (boxed.lead * zoom).clamp(0.0, 255.0) as u8 } else { 0 };
            let corners = egui::CornerRadius { nw: round, sw: round, ne: 0, se: 0 };
            ui.painter().rect(rect, corners, frame.theme.color("pill.fill"), stroke, egui::StrokeKind::Inside);
            if boxed.bar > 0.0 {
                ui.painter().rect_filled(
                    Rect::from_min_size(rect.min, Vec2::new(boxed.bar * zoom, rect.height())),
                    0.0,
                    frame.theme.color(boxed.token),
                );
            }
            ui.allocate_rect(rect, egui::Sense::hover());
            let left = if boxed.right { rect.max.x - trail - text.x } else { rect.min.x + lead };
            let place = Rect::from_min_size(Pos2::new(left, top), text + cursor);
            let before = field.text.clone();
            ui.scope_builder(egui::UiBuilder::new().max_rect(place), |ui| {
                // No height of a widget: the text edit is as high as its text, in the box.
                ui.spacing_mut().interact_size = Vec2::ZERO;
                let mut layouter = |_: &egui::Ui, text: &dyn egui::TextBuffer, _: f32| lay(text.as_str().to_owned());
                did = text_edit(ui, field, step.is_some().then_some(&mut layouter as &mut Layouter<'_>), |edit| {
                    let size = text + cursor;
                    edit.frame(egui::Frame::NONE).margin(egui::Margin::ZERO).font(font).text_color(ink).desired_width(size.x).min_size(size)
                });
            });
            // The reason was that of the text before.
            if field.text != before {
                field.error = None;
            }
            if let Some(error) = &field.error {
                let painter = ui.painter().with_clip_rect(frame.rect);
                paint_note_by_field(&painter, frame.theme, rect, error.to_string(), red);
            }
        },
    );
    (did, rect)
}

/// The id of the area of the field that [`over_the_canvas`] draws.
const OVER_THE_CANVAS: &str = "labcraft-field-in-place";

/// The field in a popup over the canvas, its corner at `corner` on the screen: below the zoom where a constant is edited
/// in its box, and for what has no box. What it did, and where it is.
fn over_the_canvas(field: &mut Field, frame: &Frame, corner: Pos2) -> (Did, Rect) {
    let red = frame.theme.color("mark.invalid");
    let mut did = Did::Nothing;
    let area = egui::Area::new(egui::Id::unique(OVER_THE_CANVAS)).order(egui::Order::Foreground).fixed_pos(corner).show(&frame.ctx, |ui| {
        let mut popup = egui::Frame::popup(ui.style());
        if field.error.is_some() {
            popup = popup.stroke(egui::Stroke::new(1.5, red));
        }
        popup.show(ui, |ui| {
            let longest = field.text.lines().map(|line| line.chars().count()).max().unwrap_or(0);
            let width = (longest as f32 * 8.0 + 24.0).clamp(if field.offers.is_some() { 200.0 } else { 64.0 }, 360.0);
            // The area keeps the size of the last field shown, which would hold this one to it.
            ui.set_min_width(width);
            did = text_edit(ui, field, None, |edit| edit.desired_width(width));
            if let Some(error) = &field.error {
                ui.label(egui::RichText::new(error.to_string()).color(red).small());
            }
            if let Some(offers) = &mut field.offers
                && !field.pending
                && offers.show(ui, &mut field.text)
            {
                field.refocus = true;
            }
        });
    });
    (did, area.response.rect)
}

/// The type of a terminal as the drawing writes it (`Mode`, `fn(f64) -> f64`), by its index in [`Drawing::types`]; empty
/// when `check` does not know it.
fn type_of(drawing: &Drawing, ty: Option<usize>) -> String {
    ty.and_then(|ty| drawing.types.get(ty)).cloned().unwrap_or_default()
}

/// The node of the named constant `name`.
fn constant_named(drawing: &Drawing, name: &str) -> Option<usize> {
    drawing.placed.iter().position(|node| node.name == name && !node.literal.is_empty())
}
