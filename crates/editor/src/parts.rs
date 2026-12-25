//! The parts of a structure in its context menu (notation 2.6, "The parts of a structure"): its arms, its carries, its
//! clauses, its `collect` lines, the `until` of a `for` and its options. The menu says what the structure has; the
//! commands judge it again.

use std::collections::HashSet;

use egui::{Pos2, Ui};
use labcraft_diagram::{Drawing, Holds, Port};

use crate::fields::FieldKind;
use crate::wiring::centre;

/// What the context menu of a structure offers, read from the drawing.
pub(crate) struct PartsMenu {
    /// The structure, as a command names it.
    structure: String,
    shape: Shape,
    /// The part that the terminal right-clicked stands for (`carry x`, `in x`, `collect y`).
    pub(crate) part: Option<String>,
    /// Whether the body reads the value of that terminal: a carry that it reads becomes no `collect` or `last`.
    pub(crate) read_inside: bool,
    /// The value whose notch was right-clicked on a loop, by the name that the body reads: "Make it a carry".
    outer: Option<String>,
    /// Whether that terminal or notch carries an `error`: a carry of one stops a `loop` on the first error (spec 6.3).
    error: bool,
    /// For the terminal of a carry on the left edge, where its initial value enters: "Make it a notch", and why it is
    /// greyed when it is. Its terminal on the right edge has "Make it a collect" and "Make it a last" (decision of the
    /// owner, 2026-12-20).
    inline: Option<Inline>,
    /// For the terminal of a carry, on either edge: "Type…" (#829), the carry, and what its list says of "No type".
    retype: Option<Retype>,
}

/// "Type…" of the terminal of a carry (#829): the carry, what its list says of "No type", and the type it has now, which
/// the list opens on.
#[derive(Clone)]
struct Retype {
    carry: String,
    no_type: crate::NoType,
    now: Option<String>,
}

/// "Make it a notch" of the terminal of a carry on the left edge: the carry, and why the entry is greyed, if it is.
struct Inline {
    carry: String,
    why: Option<String>,
}

/// The text of the entry of [`PartsMenu`] that makes a carry give way to its initial value (#808).
pub(crate) const MAKE_IT_A_NOTCH: &str = "Make it a notch";

/// The text of the entry of [`PartsMenu`] that changes the type of a carry (#829).
pub(crate) const TYPE_OF_A_CARRY: &str = "Type…";

enum Shape {
    /// A `match`, a `handle` or an `events`: the patterns of the arm right-clicked or shown, how many arms it has, and for
    /// an arm of an `events` that has a value or could, whether it has it, and the arm once that changes.
    Arms { arm: Option<String>, count: usize, value: Option<(bool, String)> },
    /// A `for` or a `loop`; `until`, a `for` that has an `until` (spec 6.2).
    Loop { each: bool, parallel: bool, continue_on_error: bool, carries: bool, until: bool },
}

/// Whether the `for` `placed` has an `until`: the part of a terminal of its body (commands.md 9.10).
fn has_until(drawing: &Drawing, placed: usize) -> bool {
    drawing.placed.get(placed).is_some_and(|node| drawing.ports.iter().any(|port| node.holds.contains(&port.body) && port.part == "until"))
}

/// The terminal of the frame of the structure `placed` that stands for a part, where its terminal `port` is. The
/// structure has a terminal of its own at that very point, the initial value of a carry or the output of a `collect`,
/// which names no part and which the pointer finds first.
fn terminal_of_a_part(drawing: &Drawing, placed: usize, port: usize) -> Option<&Port> {
    let found = drawing.ports.get(port).filter(|found| found.placed == Some(placed))?;
    let here = |other: &&Port| other.placed == Some(placed) && (other.x, other.y) == (found.x, found.y) && !other.part.is_empty();
    drawing.ports.iter().find(here)
}

/// The structure whose part the terminal `port` stands for, a carry, a clause, a `collect`, a `last` or the `until` of a
/// `for`: its menu comes before that of a wire there (notation 2.6).
pub(crate) fn structure_of_a_part(drawing: &Drawing, port: usize) -> Option<usize> {
    let placed = drawing.ports.get(port)?.placed?;
    drawing.placed.get(placed).filter(|node| !node.holds.is_empty() && !node.name.is_empty())?;
    terminal_of_a_part(drawing, placed, port).map(|_| placed)
}

/// The input of the loop `placed` where the carry whose terminal on the left edge is `left` starts: its initial value, at
/// the same point.
fn initial_of<'d>(drawing: &'d Drawing, placed: usize, left: &Port) -> Option<&'d Port> {
    let here = |port: &&Port| port.placed == Some(placed) && port.input && port.part.is_empty() && (port.x, port.y) == (left.x, left.y);
    drawing.ports.iter().find(here)
}

/// "Type…" of the terminal `found` of a carry of the loop `placed`, on either edge: the carry, and what its list says of
/// "No type", as `structure.set_carry_type` judges it (#829). Absent when the carry writes no type, or when its initial
/// value gives it none, a hole or `[]`; refused when that value has another type than the one written, which the carry
/// would take without a word (decision of the owner, 2026-12-22): a constant by its own type (spec 3.4), a value wired by
/// the type of its terminal in the frame of the loop. Offered when the drawing does not tell: the command judges it. Last,
/// the type the carry has now, which the list opens on, when `check` knows it.
fn retype(drawing: &Drawing, placed: usize, found: &Port) -> Option<Retype> {
    let carry = found.part.strip_prefix("carry ")?.to_owned();
    // The initial value enters where the terminal of the carry on the left edge stands.
    let left = drawing.ports.iter().find(|port| port.placed == Some(placed) && !port.input && port.part == found.part)?;
    let initial = initial_of(drawing, placed, left)?;
    let type_of = |port: &Port| port.ty.and_then(|ty| drawing.types.get(ty)).cloned();
    let now = type_of(left);
    if !initial.typed || initial.untyped_start {
        return Some(Retype { carry, no_type: crate::NoType::Absent, now });
    }
    let start = match &initial.holds {
        Holds::Wire if !initial.value.contains('.') => {
            let outer = drawing.placed.get(placed)?.body;
            let source = drawing.ports.iter().find(|port| !port.input && port.body == outer && port.name == initial.value);
            source.and_then(type_of)
        }
        _ => initial.literal_type.clone(),
    };
    let no_type = match (start, &now) {
        (Some(start), Some(written)) if start != *written => crate::NoType::Refused(labcraft_check::carry_keeps_its_type(&start, &carry, written)),
        _ => crate::NoType::Offered,
    };
    Some(Retype { carry, no_type, now })
}

/// Why the carry whose terminal on the left edge of the loop `placed` is `carry` cannot give way to its initial value, as
/// `structure.inline_carry` says it: it starts from a hole, or a reader of it stands where the body, or a structure in it,
/// binds another value of the name of that value, which it would read instead (R-3). None when it can.
pub(crate) fn why_not_inline(drawing: &Drawing, placed: usize, carry: &Port) -> Option<String> {
    let name = carry.part.strip_prefix("carry ")?;
    let initial = initial_of(drawing, placed, carry)?;
    match initial.holds {
        Holds::Hole => return Some(format!("The carry `{name}` starts from a hole: there is no outer value to read")),
        Holds::Wire => {}
        // A named constant has no type of its own (spec 5.1); the command refuses it with the same text.
        _ if initial.typed => {
            return Some(format!("The carry `{name}` writes its type, which a named constant cannot keep: its readers could read another type"));
        }
        _ => return None,
    }
    // Compared by the first segment of a path (`step` of `step.low`), as the scopes name values.
    let first = |value: &str| value.split('.').next().unwrap_or_default().to_owned();
    let outer = first(&initial.value);
    let outer = outer.as_str();
    let body = *drawing.placed.get(placed)?.holds.first()?;
    // The bodies that bind the name of the carry, and that of the value, for themselves: by an output of one of their
    // nodes, a value given at their head; not an outer value read there, nor the carry itself. One pass over the ports.
    let (mut own, mut other) = (HashSet::new(), HashSet::new());
    for port in drawing.ports.iter().filter(|port| !port.input && !port.notch && !(port.body == body && port.part == carry.part)) {
        if port.name == name {
            own.insert(port.body);
        }
        if port.name == outer {
            other.insert(port.body);
        }
    }
    // A reader of that name in the body of the loop or in a structure in it, up to the body of the loop, a body at a time
    // (as many as there are bodies at most): one outside reads the output, not the carry.
    let hidden = drawing.ports.iter().filter(|port| port.input && first(&port.value) == name).any(|reader| {
        let (mut at, mut hides) = (reader.body, false);
        for _ in 0..=drawing.bodies.len() {
            // A body that binds the name of the carry for itself: the reader reads that one, not the carry.
            if at != body && own.contains(&at) {
                return false;
            }
            hides |= other.contains(&at);
            if at == body {
                return hides;
            }
            match drawing.bodies.get(at).and_then(|found| found.owner).and_then(|owner| drawing.placed.get(owner)) {
                Some(around) => at = around.body,
                None => return false,
            }
        }
        false
    });
    hidden.then(|| format!("A reader of the carry `{name}` stands where the body binds another `{outer}` (R-3): it would read that one"))
}

/// The notch within `reach` units of `at`: `named`, the terminal there, or one without a name, since a value read under two
/// names has two, which name neither.
pub(crate) fn notch_near(drawing: &Drawing, at: Pos2, named: Option<usize>, reach: f32, visible: &dyn Fn(Option<usize>) -> bool) -> Option<usize> {
    let unnamed = || {
        let notches = drawing.ports.iter().enumerate().filter(|(_, port)| port.notch && visible(port.within));
        let near = notches.map(|(index, port)| (index, centre(port).distance(at))).filter(|(_, distance)| *distance <= reach);
        near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(index, _)| index)
    };
    named.or_else(unnamed)
}

/// The loop whose edge has the notch `port`, where an outer value enters it; an arm has none of its own (notation 5.2).
/// None when `under`, the node under the pointer, is another one than that loop or the structure around it: the reach of
/// a terminal covers it at a small zoom.
pub(crate) fn notch_of_a_loop(drawing: &Drawing, port: usize, under: Option<usize>) -> Option<usize> {
    let placed = drawing.ports.get(port).filter(|found| found.notch)?.placed?;
    let node = drawing.placed.get(placed)?;
    drawing.bodies.get(*node.holds.first()?).filter(|body| body.looping)?;
    let around = |other: usize| drawing.placed.get(other).is_some_and(|other| other.holds.contains(&node.body));
    under.is_none_or(|other| other == placed || around(other)).then_some(placed)
}

/// The name that the body of the loop `placed` reads the value of its `notch` under: that of the value, or one that a line
/// gives it (`a = b`, R-4), which the notch does not show. Each has a notch of its own.
fn name_read(drawing: &Drawing, placed: usize, notch: &Port) -> Option<String> {
    let body = *drawing.placed.get(placed)?.holds.first()?;
    let inside = drawing.groups.iter().filter_map(|group| group.wire.as_ref()).filter(|wire| wire.body == body);
    inside
        .flat_map(|wire| wire.readers.iter().zip(&wire.entries))
        .filter(|(reader, _)| reader.1.first() == Some(&(notch.x, notch.y)))
        .find_map(|(_, entry)| entry.as_deref()?.split_once(" -> ").map(|(name, _)| name.to_owned()))
}

/// What the menu chose.
pub(crate) enum Chosen {
    /// "Add arm…": the list of the arms of an `events`, the field of another structure.
    AddArm,
    /// A field in place to open, with its text.
    Field(FieldKind, String),
    Intent(crate::Intent),
}

impl PartsMenu {
    /// The menu of the structure `placed`; `arm`, the rank of the arm whose tab was right-clicked; `port`, the terminal
    /// right-clicked. None for a node that is no structure, or that no command names.
    pub fn of(drawing: &Drawing, placed: usize, arm: Option<usize>, port: Option<usize>, shown: &dyn Fn(usize) -> bool) -> Option<PartsMenu> {
        let node = drawing.placed.get(placed)?;
        let first = drawing.bodies.get(*node.holds.first()?)?;
        if node.name.is_empty() {
            return None;
        }
        let terminal = port.and_then(|at| terminal_of_a_part(drawing, placed, at));
        // The only `in` clause of a `for` goes with it (commands.md 6.7), as the last arm of a `match` does.
        let clauses = || drawing.ports.iter().filter(|other| other.placed == Some(placed) && other.part.starts_with("in ")).count();
        let part = terminal.map(|found| found.part.clone()).filter(|part| !part.starts_with("in ") || clauses() > 1);
        // The terminal of a carry on the left edge knows whether the body reads it, the one on the right edge does not.
        let read_inside =
            terminal.is_some_and(|found| drawing.ports.iter().any(|other| other.read && other.placed == Some(placed) && other.part == found.part));
        let notch = port.filter(|&at| notch_of_a_loop(drawing, at, None) == Some(placed)).and_then(|at| drawing.ports.get(at));
        let outer = notch.and_then(|found| name_read(drawing, placed, found));
        let type_of = |found: Option<&'_ Port>| found.and_then(|found| found.ty).and_then(|ty| drawing.types.get(ty));
        // A `collect` of errors gives an `[error]`; a notch has the type that its carry will have.
        let error = type_of(terminal).is_some_and(|text| text.trim_start_matches('[').trim_end_matches(']') == "error")
            || type_of(notch).is_some_and(|text| *text == "error");
        let shape = if first.looping {
            let carries = node.holds.iter().any(|&body| drawing.ports.iter().any(|port| port.body == body && port.part.starts_with("carry ")));
            let until = first.each && has_until(drawing, placed);
            Shape::Loop { each: first.each, parallel: first.parallel, continue_on_error: first.continue_on_error, carries, until }
        } else {
            // The arm right-clicked, else the one shown.
            let rank = arm.or_else(|| {
                drawing.arms.iter().enumerate().find(|(index, found)| found.structure == node.key && shown(*index)).map(|(_, found)| found.arm)
            });
            let body = rank.and_then(|rank| node.holds.get(rank)).and_then(|&body| drawing.bodies.get(body)).filter(|body| !body.arm.is_empty());
            let value = body.and_then(|body| {
                if body.events {
                    crate::sources::toggled(drawing, &body.arm)
                } else if body.handle {
                    crate::sources::toggled_other(drawing, &body.arm)
                } else {
                    None
                }
            });
            Shape::Arms { arm: body.map(|body| body.arm.clone()), count: node.holds.len(), value }
        };
        // The terminal of a carry on the left edge gives its value to the body; the one on the right edge takes its `next`.
        let inline = terminal.filter(|found| !found.input).and_then(|found| {
            let carry = found.part.strip_prefix("carry ")?.to_owned();
            Some(Inline { carry, why: why_not_inline(drawing, placed, found) })
        });
        let retype = terminal.and_then(|found| retype(drawing, placed, found));
        Some(PartsMenu { structure: node.name.clone(), shape, part, read_inside, outer, error, inline, retype })
    }

    /// Its entries, after those of any node; what one chose.
    pub fn ui(&self, ui: &mut Ui) -> Option<Chosen> {
        let structure = self.structure.clone();
        let mut chosen = None;
        ui.separator();
        match &self.shape {
            Shape::Arms { arm, count, value } => {
                if ui.button("Add arm…").clicked() {
                    chosen = Some(Chosen::AddArm);
                }
                if let Some(arm) = arm {
                    if ui.button(format!("Edit patterns of `{}`…", shown_arm(arm))).clicked() {
                        chosen = Some(Chosen::Field(FieldKind::Patterns { structure: structure.clone(), arm: arm.clone() }, arm.clone()));
                    }
                    if let Some((mut with, patterns)) = value.clone()
                        && ui.checkbox(&mut with, "With its value").clicked()
                    {
                        chosen = Some(Chosen::Intent(crate::Intent::SetPatterns { structure: structure.clone(), arm: arm.clone(), patterns }));
                    }
                    if *count > 1 && ui.button(format!("Remove arm `{}`", shown_arm(arm))).clicked() {
                        chosen = Some(Chosen::Intent(crate::Intent::RemovePart { structure: structure.clone(), part: arm.clone() }));
                    }
                }
            }
            Shape::Loop { each, parallel, continue_on_error, carries, until } => {
                if !parallel && ui.button("Add carry…").clicked() {
                    chosen = Some(Chosen::Field(FieldKind::AddCarry { structure: structure.clone() }, "acc = 0".to_owned()));
                }
                if *each && ui.button("Add clause…").clicked() {
                    chosen = Some(Chosen::Intent(crate::Intent::AddClause { structure: structure.clone(), over: None }));
                }
                // The `until` of a `for` (0.7.0): added with a hole, removed; a `for parallel` has neither (notation 2.6).
                if *each && !parallel && !until && ui.button("Add until").clicked() {
                    chosen = Some(Chosen::Intent(crate::Intent::AddUntil { structure: structure.clone(), value: None }));
                }
                if *each && !parallel && *until && self.part.as_deref() != Some("until") && ui.button("Remove until").clicked() {
                    chosen = Some(Chosen::Intent(crate::Intent::RemovePart { structure: structure.clone(), part: "until".to_owned() }));
                }
                if let Some(part) = &self.part
                    && ui.button(format!("Remove {}", part_label(part))).clicked()
                {
                    chosen = Some(Chosen::Intent(crate::Intent::RemovePart { structure: structure.clone(), part: part.clone() }));
                }
                if let Some(retype) = &self.retype
                    && ui.button(TYPE_OF_A_CARRY).clicked()
                {
                    let Retype { carry, no_type, now } = retype.clone();
                    chosen = Some(Chosen::Intent(crate::Intent::PickCarryType { structure: structure.clone(), carry, no_type, now }));
                }
                let stops = self.error && !each && !continue_on_error;
                if let Some(Inline { carry, why }) = &self.inline {
                    let entry = ui.add_enabled(why.is_none(), egui::Button::new(MAKE_IT_A_NOTCH));
                    let entry = match why {
                        Some(why) => entry.on_disabled_hover_text(why),
                        None => match passage_warning("carry", "notch", stops) {
                            Some(warning) => entry.on_hover_text(warning),
                            None => entry,
                        },
                    };
                    if entry.clicked() {
                        chosen = Some(Chosen::Intent(crate::Intent::InlineCarry { structure: structure.clone(), carry: carry.clone() }));
                    }
                } else if let Some(part) = &self.part
                    && let Some(to) = passage_menu(ui, part, *parallel, self.read_inside, stops)
                {
                    chosen = Some(Chosen::Intent(crate::Intent::SetPassage { structure: structure.clone(), part: part.clone(), to }));
                }
                // The notch of an outer value (#785): the loop carries it from then on.
                if let Some(value) = &self.outer {
                    let entry = ui.add_enabled(!parallel, egui::Button::new("Make it a carry"));
                    let entry = entry.on_disabled_hover_text("A `for parallel` takes no carry (spec 6.2)");
                    let entry = match passage_warning("", "carry", self.error && !each && !continue_on_error) {
                        Some(warning) => entry.on_hover_text(warning),
                        None => entry,
                    };
                    if entry.clicked() {
                        chosen = Some(Chosen::Intent(crate::Intent::MakeCarry { structure: structure.clone(), value: value.clone() }));
                    }
                }
                if *each {
                    let mut on = *parallel;
                    let entry = ui.add_enabled(!carries || *parallel, egui::Checkbox::new(&mut on, "Parallel"));
                    let entry = entry.on_disabled_hover_text("A `for parallel` takes no carry (spec 6.2): remove its carries first");
                    if entry.clicked() {
                        chosen = Some(Chosen::Intent(crate::Intent::SetOption { structure: structure.clone(), option: "parallel", on }));
                    }
                } else {
                    let mut on = *continue_on_error;
                    if ui.checkbox(&mut on, "Continue on error").clicked() {
                        chosen = Some(Chosen::Intent(crate::Intent::SetOption { structure: structure.clone(), option: "continue_on_error", on }));
                    }
                }
            }
        }
        if chosen.is_some() {
            ui.close();
        }
        chosen
    }
}

/// "Make it a carry", "Make it a collect", "Make it a last" for the terminal of a part of a loop (notation 2.6): the other
/// two kinds, none for an `in` clause. A `for parallel` takes no carry (spec 6.2); a carry that the body reads becomes
/// neither of the others, and the tooltip says why. `stops`: the part carries an `error` in a `loop` that stops on one
/// (spec 6.3), and the tooltip says what the change does to that. What one chose, as `structure.set_passage` takes `to`.
fn passage_menu(ui: &mut Ui, part: &str, parallel: bool, read_inside: bool, stops: bool) -> Option<&'static str> {
    let (kind, name) = part.split_once(' ').unwrap_or(("", ""));
    let mut chosen = None;
    for (to, enabled) in passages_offered(part, parallel, read_inside) {
        let entry = ui.add_enabled(enabled, egui::Button::new(format!("Make it a {to}")));
        let entry = entry.on_disabled_hover_text(format!("The body reads the carry `{name}`: a `{to}` has no value of the iteration before"));
        let entry = match passage_warning(kind, to, stops) {
            Some(warning) => entry.on_hover_text(warning),
            None => entry,
        };
        if entry.clicked() {
            chosen = Some(to);
        }
    }
    chosen
}

/// The entries of [`passage_menu`] for a part: each kind it can become, and whether its entry is enabled.
pub(crate) fn passages_offered(part: &str, parallel: bool, read_inside: bool) -> Vec<(&'static str, bool)> {
    let Some((kind, _)) = part.split_once(' ') else { return Vec::new() };
    if !matches!(kind, "carry" | "collect" | "last") {
        return Vec::new();
    }
    ["carry", "collect", "last"]
        .into_iter()
        .filter(|to| *to != kind && !(*to == "carry" && parallel))
        .map(|to| (to, !(kind == "carry" && read_inside)))
        .collect()
}

/// What changing a part of kind `kind` into `to` does to a `loop` that stops on the first error that a carry holds
/// (spec 6.3, decision of the owner, 2026-11-18): said, not refused.
pub(crate) fn passage_warning(kind: &str, to: &str, stops: bool) -> Option<&'static str> {
    match (stops, kind == "carry", to == "carry") {
        (true, true, false) => Some("This loop no longer stops on the first error: only a carry of an `error` stops it (spec 6.3)"),
        (true, false, true) => Some("This loop will stop on the first error that the carry holds (spec 6.3)"),
        _ => None,
    }
}

/// An arm as a tab writes it: `_` is `other`, `_(err)` `other (err)` (notation 5.2).
fn shown_arm(patterns: &str) -> String {
    let shown = |pattern: &str| labcraft_diagram::other_of(pattern).unwrap_or_else(|| pattern.to_owned());
    patterns.split(", ").map(shown).collect::<Vec<_>>().join(", ")
}

/// A part as its entry names it: `carry x`, `clause x`, `collect y`.
fn part_label(part: &str) -> String {
    match part.strip_prefix("in ") {
        Some(name) => format!("clause `{name}`"),
        None => match part.split_once(' ') {
            Some((kind, name)) => format!("{kind} `{name}`"),
            None => part.to_owned(),
        },
    }
}

/// Where the field of a part opens, in units: on the tab of its arm, else at the corner of the structure; for a carry, on
/// the left edge of its frame.
pub(crate) fn field_at(drawing: &Drawing, placed: usize, kind: &FieldKind) -> Pos2 {
    let node = drawing.placed.get(placed);
    let corner = node.map_or(Pos2::ZERO, |node| Pos2::new(node.x as f32, node.y as f32) / 100.0);
    match kind {
        FieldKind::AddCarry { .. } => node
            .and_then(|node| node.holds.first())
            .and_then(|&body| drawing.bodies.get(body))
            .map_or(corner, |body| Pos2::new(body.frame.0 as f32, (body.frame.1 + body.frame.3 / 2) as f32) / 100.0 - egui::Vec2::new(24.0, 0.0)),
        FieldKind::Patterns { arm, .. } => drawing
            .tabs
            .iter()
            .find(|tab| {
                tab.structure == placed
                    && drawing
                        .arms
                        .get(tab.arm)
                        .and_then(|found| node?.holds.get(found.arm))
                        .and_then(|&body| drawing.bodies.get(body))
                        .is_some_and(|body| &body.arm == arm)
            })
            .map_or(corner, |tab| Pos2::new(tab.x as f32, tab.y as f32) / 100.0),
        _ => corner - egui::Vec2::new(0.0, 14.0),
    }
}

/// A part asked for from the command palette, on the one structure selected (notation 2.6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PartAsked {
    AddArm,
    AddCarry,
    AddClause,
    ContinueOnError,
    Parallel,
}

impl crate::Canvas {
    /// "Add arm…" of the structure `placed`, or its `+`: for an `events`, the list of what its arm can wait on, which the
    /// host shows under the `+` (notation 2.7), or above a structure unfolded, which has none; for another, the field of its
    /// patterns opens (notation 2.6). Nothing while a field waits for its answer.
    pub(crate) fn add_arm(&mut self, drawing: &Drawing, placed: usize, shown: &dyn Fn(&labcraft_diagram::Tab) -> bool) -> Option<crate::Intent> {
        let structure = drawing.placed.get(placed)?.name.clone();
        let Some(offers) = crate::sources::arms_offered(drawing, &self.index, placed) else {
            self.edit_part(placed, FieldKind::AddArm { structure }, String::new());
            return None;
        };
        if self.waiting() {
            return None;
        }
        let plus = plus_tabs(drawing, &|_| egui::Vec2::ZERO, shown).into_iter().find(|(found, _)| *found == placed);
        let beside = plus
            .map_or_else(|| egui::Rect::from_pos(field_at(drawing, placed, &FieldKind::AddArm { structure: structure.clone() })), |(_, area)| area);
        let beside = egui::Rect::from_min_max(self.screen_of(beside.min), self.screen_of(beside.max));
        Some(crate::Intent::ListArms { structure, offers, beside })
    }

    /// "Type it…" of that list: the field where the source of a new arm of `structure` is typed (notation 2.6), open on
    /// `text`. False when the structure is not drawn any more.
    pub fn type_arm(&mut self, structure: &str, text: &str) -> bool {
        let placed = self.drawing.as_ref().and_then(|drawing| drawing.placed.iter().position(|node| node.name == structure));
        placed.is_some_and(|placed| self.edit_part(placed, FieldKind::AddArm { structure: structure.to_owned() }, text.to_owned()))
    }

    /// A part of the one structure selected, as its context menu gives it: a field opens, or what it asks for comes
    /// with the next frame. Why not, for the status bar, when the selection is not a structure of that kind.
    pub fn ask_part(&mut self, shown: &crate::Shown, asked: PartAsked) -> Result<(), String> {
        let Some(drawing) = self.drawing.clone() else { return Err("no function is shown".to_owned()) };
        let found = self.index.find(&drawing, &shown.selection);
        let nodes: Vec<usize> = found.nodes.iter().copied().collect();
        let (Some(&placed), 1) = (nodes.first(), nodes.len()) else { return Err("select one structure".to_owned()) };
        let Some(node) = drawing.placed.get(placed).filter(|node| !node.holds.is_empty() && !node.name.is_empty()) else {
            return Err("select one structure".to_owned());
        };
        let Some(first) = node.holds.first().and_then(|&body| drawing.bodies.get(body)) else { return Err("select one structure".to_owned()) };
        let structure = node.name.clone();
        let carries = node.holds.iter().any(|&body| drawing.ports.iter().any(|port| port.body == body && port.part.starts_with("carry ")));
        match asked {
            PartAsked::AddArm if !first.looping => {
                let arms = crate::arms_shown(&drawing, shown);
                if let Some(intent) = self.add_arm(&drawing, placed, &|tab| crate::tab_shown(&drawing, &arms, tab)) {
                    self.queued.push(intent);
                }
            }
            PartAsked::AddArm => return Err("a loop has one body: arms are for a `match`, a `handle` or an `events`".to_owned()),
            PartAsked::AddCarry if first.parallel => return Err("a `for parallel` takes no carry (spec 6.2)".to_owned()),
            PartAsked::AddCarry if first.looping => {
                self.edit_part(placed, FieldKind::AddCarry { structure }, "acc = 0".to_owned());
            }
            PartAsked::AddClause if first.each => self.queued.push(crate::Intent::AddClause { structure, over: None }),
            PartAsked::ContinueOnError if first.looping && !first.each => {
                self.queued.push(crate::Intent::SetOption { structure, option: "continue_on_error", on: !first.continue_on_error });
            }
            PartAsked::Parallel if first.each && carries && !first.parallel => {
                return Err("a `for parallel` takes no carry (spec 6.2): remove its carries first".to_owned());
            }
            PartAsked::Parallel if first.each => {
                self.queued.push(crate::Intent::SetOption { structure, option: "parallel", on: !first.parallel });
            }
            PartAsked::AddCarry => return Err("a carry is for a `for` or a `loop`".to_owned()),
            PartAsked::AddClause | PartAsked::Parallel => return Err("an `in` clause and `parallel` are for a `for`".to_owned()),
            PartAsked::ContinueOnError => return Err("`continue_on_error` is for a `loop`".to_owned()),
        }
        Ok(())
    }
}

/// The `+` after the last tab of each `match`, `handle` or `events` shown in tabs (notation 2.6), in units: what a click
/// on it opens, "Add arm…". It stands right after the last tab, or the last part of the selector, as high as a tab, in
/// the room that the row leaves for it inside the frame.
pub(crate) fn plus_tabs(
    drawing: &Drawing,
    offset_of: &dyn Fn(usize) -> egui::Vec2,
    shown: &dyn Fn(&labcraft_diagram::Tab) -> bool,
) -> Vec<(usize, egui::Rect)> {
    let mut last: std::collections::BTreeMap<usize, egui::Rect> = std::collections::BTreeMap::new();
    for tab in drawing.tabs.iter().filter(|tab| shown(tab)) {
        let corner = Pos2::new(tab.x as f32, tab.y as f32) / 100.0 + offset_of(tab.structure);
        let area = egui::Rect::from_min_size(corner, egui::Vec2::new(tab.width as f32, tab.height as f32) / 100.0);
        let entry = last.entry(tab.structure).or_insert(area);
        if area.max.x > entry.max.x {
            *entry = area;
        }
    }
    last.into_iter()
        .filter(|(structure, _)| drawing.placed.get(*structure).is_some_and(|node| !node.name.is_empty()))
        .map(|(structure, area)| {
            // A square as high as a tab, at the end of the room that the row leaves for it.
            let (room, side) = (labcraft_diagram::plus_room() as f32 / 100.0, area.height());
            (structure, egui::Rect::from_min_size(Pos2::new(area.max.x + room - side, area.min.y), egui::Vec2::splat(side)))
        })
        .collect()
}

/// How high the corner of the inner right edge of a `for` that takes its `until` is, in units: above its error register,
/// or the bottom of its frame (decision of the owner, 2026-12-09).
const UNTIL_CORNER: f32 = 24.0;

/// The `for` whose `until` a wire of a `bool` from `source`, at `at`, would give (notation 2.6, "The `until` of a
/// `for`"): within `reach` of the inner right edge of the body that holds the value, in the corner above its error
/// register, of a `for` shown, not parallel, that has no `until` yet. Its name as a command names it, and where its `until`
/// terminal shows, in units.
pub(crate) fn until_corner(
    drawing: &Drawing,
    source: &labcraft_diagram::Port,
    at: Pos2,
    reach: f32,
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<(String, Pos2)> {
    if source.input || source.name.is_empty() || source.ty.and_then(|ty| drawing.types.get(ty)).map(String::as_str) != Some("bool") {
        return None;
    }
    let body = drawing.bodies.get(source.body).filter(|body| body.each && !body.parallel)?;
    let owner = body.owner?;
    let node = drawing.placed.get(owner).filter(|node| !node.name.is_empty())?;
    let within = drawing.ports.iter().find(|port| port.placed == Some(owner)).and_then(|port| port.within);
    if !visible(within) || has_until(drawing, owner) {
        return None;
    }
    let (x, y, width, height) = body.frame;
    let right = (x + width) as f32 / 100.0;
    if (at.x - right).abs() > reach {
        return None;
    }
    // The error register: the lowest carry of an `error` on the right edge (notation 5.1), whose box the corner is above.
    let next = format!("{}.next.", node.name);
    let register = drawing
        .ports
        .iter()
        .filter(|port| port.body == source.body && port.input && port.name.starts_with(&next))
        .filter(|port| port.ty.and_then(|ty| drawing.types.get(ty)).is_some_and(|ty| ty == "error"))
        .map(|port| centre(port).y - 8.0)
        .reduce(f32::max);
    let bottom = register.unwrap_or((y + height) as f32 / 100.0);
    let inside = at.y <= bottom && at.y >= bottom - UNTIL_CORNER;
    inside.then(|| (node.name.clone(), Pos2::new(right, bottom - UNTIL_CORNER / 2.0)))
}

/// The inner right edge of the frame that holds a value, where a wire from it adds an output (notation 2.7), in units.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OutEdge {
    /// Where it lights: the edge of the structure.
    pub x: f32,
    /// The right of the body, from which a drop is on it.
    inner: f32,
    pub top: f32,
    pub bottom: f32,
    /// What it makes: `New output`, or the mark of a loop.
    pub makes: String,
}

impl OutEdge {
    /// Whether a drop at `at` is on it.
    pub fn holds(&self, at: Pos2, reach: f32) -> bool {
        (self.inner - reach..=self.x + reach).contains(&at.x) && (self.top..=self.bottom).contains(&at.y)
    }
}

/// The edge of [`OutEdge`] for a wire from `source`, a value of the body of a loop or of an arm itself, shown: what
/// [`edge_drop`] makes there, `alt` a `last` in place of a `collect`.
pub(crate) fn out_edge(drawing: &Drawing, source: &labcraft_diagram::Port, alt: bool, visible: &dyn Fn(Option<usize>) -> bool) -> Option<OutEdge> {
    let body = drawing.bodies.get(source.body)?;
    let (x, y, width, height) = body.frame;
    let units = |value: i64| value as f32 / 100.0;
    let wall = body.owner.and_then(|owner| drawing.placed.get(owner)).map_or(x + width, |node| node.x + node.width);
    let (inner, x, top, bottom) = (units(x + width), units(wall), units(y), units(y + height));
    // The middle of the edge, off the corner of an `until`, which has its own mark.
    let makes = match edge_drop(drawing, source, Pos2::new(x, (top + bottom) / 2.0), 1.0, alt, visible)? {
        crate::Intent::AddYield { .. } => "New output".to_owned(),
        crate::Intent::AddCollect { last, .. } => crate::wiring::passage_marks(&[if last { "last" } else { "collect" }]),
        _ => return None,
    };
    Some(OutEdge { inner, x, top, bottom, makes })
}

/// Where a wire from `source` dropped at `at`, on no terminal, adds a part (notation 2.6): in the corner of the inner right
/// edge of a `for` above its error register, a wire of a `bool`, its `until`; elsewhere on the inner right edge of a loop
/// that holds the value, a `collect`, or a `last` with `alt`; on that of an arm shown that holds it, a `yield`; on the
/// left edge of a `for` that the value comes into from outside, a clause.
pub(crate) fn edge_drop(
    drawing: &Drawing,
    source: &labcraft_diagram::Port,
    at: Pos2,
    reach: f32,
    alt: bool,
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<crate::Intent> {
    if source.input || source.name.is_empty() {
        return None;
    }
    if let Some((structure, _)) = until_corner(drawing, source, at, reach, visible) {
        return Some(crate::Intent::AddUntil { structure, value: Some(source.name.clone()) });
    }
    let inside = |mut body: usize, outer: usize| {
        for _ in 0..=drawing.bodies.len() {
            if body == outer {
                return true;
            }
            let Some(next) = drawing.bodies.get(body).and_then(|found| found.owner).and_then(|owner| drawing.placed.get(owner)) else {
                return false;
            };
            body = next.body;
        }
        false
    };
    let mut best: Option<(f32, crate::Intent)> = None;
    for (index, body) in drawing.bodies.iter().enumerate() {
        let Some(owner) = body.owner.filter(|_| body.looping || !body.arm.is_empty()) else { continue };
        let Some(node) = drawing.placed.get(owner).filter(|node| !node.name.is_empty()) else { continue };
        let (x, y, width, height) = body.frame;
        let (left, right) = (x as f32 / 100.0, (x + width) as f32 / 100.0);
        // An arm has no box (notation 5.2): its edge is that of its structure, a margin past it.
        let wall = if body.looping { right } else { right.max((node.x + node.width) as f32 / 100.0) };
        let (top, bottom) = (y as f32 / 100.0, (y + height) as f32 / 100.0);
        if at.y < top || at.y > bottom {
            continue;
        }
        // A `collect` reads a value of the loop body itself: one from an arm or an inner loop is taken out by a wire; a
        // `yield`, a value of the arm itself (#380).
        let candidate = if (right - reach..=wall + reach).contains(&at.x) && source.body == index {
            let intent = if body.looping {
                crate::Intent::AddCollect { structure: node.name.clone(), value: source.name.clone(), last: alt }
            } else {
                crate::Intent::AddYield { structure: node.name.clone(), arm: body.arm.clone(), value: source.name.clone() }
            };
            Some(((at.x - wall).abs(), intent))
        } else if body.each && (at.x - left).abs() <= reach && !inside(source.body, index) {
            Some(((at.x - left).abs(), crate::Intent::AddClause { structure: node.name.clone(), over: Some(source.name.clone()) }))
        } else {
            None
        };
        // Its structure shown, and in tabs, the arm shown.
        let within = drawing.ports.iter().find(|port| port.placed == Some(owner)).and_then(|port| port.within);
        let tabbed = || {
            let rank = node.holds.iter().position(|&held| held == index);
            drawing.arms.iter().position(|arm| arm.structure == node.key && Some(arm.arm) == rank)
        };
        if candidate.is_none() || !visible(within) || (!body.looping && tabbed().is_some_and(|tabbed| !visible(Some(tabbed)))) {
            continue;
        }
        if let Some((distance, intent)) = candidate
            && best.as_ref().is_none_or(|(nearest, _)| distance < *nearest)
        {
            best = Some((distance, intent));
        }
    }
    best.map(|(_, intent)| intent)
}
