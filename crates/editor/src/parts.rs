//! The parts of a structure in its context menu (notation 2.6, "The parts of a structure"): its arms, its carries, its
//! clauses, its `collect` lines, the `until` of a `for` and its options. The menu says what the structure has; the
//! commands judge it again.

use egui::Pos2;
use kit_i18n::{Said, en, says, tf, tl};
use labcraft_diagram::{Drawing, Holds, Port, goes_on_the_bottom_line, right_edge, takes_heights};

use crate::Intent;
use crate::fields::FieldKind;
use crate::menu::{Does, Entry, Item};
use crate::wiring::centre;

/// Why a `for parallel` is given no carry, and none of its parts becomes one.
fn no_carry_in_parallel() -> Said {
    says!("A `for parallel` takes no carry (spec 6.2)")
}

/// What the menu of a structure, and of a terminal of one of its parts, offers, read from the drawing.
pub(crate) struct PartsMenu {
    /// The structure, as a command names it.
    structure: String,
    shape: Shape,
    /// The part that the terminal right-clicked stands for (`carry x`, `in x`, `collect y`).
    pub(crate) part: Option<String>,
    /// That part is the only `in` clause of a `for`, which goes with it alone (commands.md 6.7).
    only_clause: bool,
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
    why: Option<Said>,
}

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

/// The terminal of the frame of the structure `placed` that stands for a part, where its terminal `port` is: that terminal, or
/// the one inside of its square when it is the one outside, the initial value of a carry or the output of a `collect`, which
/// names no part (notation 5.1).
pub(crate) fn terminal_of_a_part(drawing: &Drawing, placed: usize, port: usize) -> Option<&Port> {
    let found = drawing.ports.get(port).filter(|found| found.placed == Some(placed))?;
    Some(found).filter(|found| !found.part.is_empty()).or_else(|| drawing.ports.get(found.facing?).filter(|other| !other.part.is_empty()))
}

pub(crate) fn no_command_names_it() -> Said {
    says!("No command names this structure: give it a label first")
}

/// Why nothing moves or removes an output bound to `_`.
pub(crate) fn no_name() -> Said {
    says!("This output has no name: name it in `{view}` first", view = says!("Text"))
}

/// Why the only clause of a `for` stays.
fn the_only_clause() -> Said {
    says!("It is the only clause of the `for`: delete the `for` instead")
}

/// What Delete on the square that the terminal `port` stands for removes (notation 2.6), as "Remove …" of its menu does: the
/// structure and its part, as `structure.remove_part` names them; else why it removes nothing. A value that passes as it is is no
/// part.
pub(crate) fn removed_by_its_square(drawing: &Drawing, port: usize) -> Option<Result<(String, String), Said>> {
    let found = drawing.ports.get(port)?;
    let Some(menu) = PartsMenu::of(drawing, found.placed?, None, Some(port), &|_| true) else {
        return Some(Err(no_command_names_it()));
    };
    let name = &found.caption;
    Some(match menu.part {
        Some(_) if menu.only_clause => Err(the_only_clause()),
        Some(part) => Ok((menu.structure, part)),
        None if is_of_a_loop(drawing, found) && gives_an_output(drawing, found) => Err(no_name()),
        None if gives_an_output(drawing, found) => Err(says!("`{name}` is an output: Delete does not remove it", name)),
        None => Err(says!("`{name}` enters as it is: Delete removes nothing", name)),
    })
}

/// Whether the structure of `port` is a loop.
fn is_of_a_loop(drawing: &Drawing, port: &Port) -> bool {
    let body = || drawing.bodies.get(*drawing.placed.get(port.placed?)?.holds.first()?);
    body().is_some_and(|body| body.looping)
}

/// Whether the square of `port`, which stands for no part, is that of an output: of a `match`, a `handle` or an `events`, or one without
/// a name of a loop, `_`, whose `collect` or `last` no command names.
fn gives_an_output(drawing: &Drawing, port: &Port) -> bool {
    !port.frame && !crate::wiring::is_notch(drawing, port)
}

/// The terminal outside of the square that the terminal `port` stands for, when it is that of an output of a structure: a `collect`, a `last` or a
/// `yield`; none for a carry, whose square on the right edge has no height of its own.
pub(crate) fn output_outside(drawing: &Drawing, port: usize) -> Option<usize> {
    let found = drawing.ports.get(port)?;
    drawing.placed.get(found.placed?).filter(|node| !node.holds.is_empty())?;
    let outside = if found.frame { found.facing? } else { port };
    let output = drawing.ports.get(outside).filter(|output| !output.input && !output.frame)?;
    let inside = output.facing.and_then(|inside| drawing.ports.get(inside));
    let is_carry = inside.is_some_and(|inside| labcraft_diagram::carry_of(inside).is_some());
    (!is_carry && (inside.is_some() || !is_of_a_loop(drawing, output))).then_some(outside)
}

/// What the tooltip of a square says, by the terminal `port` that stands for it: what the structure does with the value, and the entry of
/// `layout` that fixes its height.
pub(crate) fn square_says(drawing: &Drawing, port: usize) -> Option<String> {
    let kind = square_kind(drawing, port)?.to_string();
    let found = drawing.ports.get(output_outside(drawing, port).unwrap_or(port))?;
    if !found.fixed {
        return Some(kind);
    }
    let entry = crate::edge::square_named(drawing, port).ok();
    let origin = found.placed.and_then(|placed| drawing.placed.get(placed)).map(|node| node.corner().1);
    Some(match entry.zip(origin) {
        Some((entry, origin)) => {
            format!("{kind}\n{}", tf!("Height fixed (`{entry} at {y}` in `layout`)", entry, y = crate::rerouting::unit(found.y - origin)))
        }
        None => kind,
    })
}

/// What the structure does with the value of the square that the terminal `port` stands for: `carry sum`, `outer value k`.
pub(crate) fn square_kind(drawing: &Drawing, port: usize) -> Option<Said> {
    let found = drawing.ports.get(port)?;
    let part = found.placed.and_then(|placed| terminal_of_a_part(drawing, placed, port)).map(|found| found.part.as_str());
    Some(match part.and_then(|part| part.split_once(' ')) {
        Some(("in", name)) => says!("clause {name}", name),
        Some((kind, name)) => Said::as_it_is(format!("{kind} {name}")),
        None if gives_an_output(drawing, found) => says!("output {name}", name = &found.caption),
        None => says!("outer value {name}", name = &found.caption),
    })
}

/// The input of a loop where the carry whose terminal on the left edge is `left` starts: its initial value, outside
/// of the same square.
fn initial_of<'d>(drawing: &'d Drawing, left: &Port) -> Option<&'d Port> {
    drawing.ports.get(left.facing?)
}

/// "Type…" of the terminal `found` of a carry of the loop `placed`, on either edge: the carry, and what its list says of
/// "No type", as `structure.set_carry_type` judges it (#829). Absent when the carry writes no type, or when its initial
/// value gives it none, a hole or `[]`; refused when that value has another type than the one written, which the carry
/// would take without a word (decision of the owner, 2026-12-22): a constant by its own type (spec 3.4), a value wired by
/// the type of its terminal in the frame of the loop. Offered when the drawing does not tell: the command judges it. Last,
/// the type the carry has now, which the list opens on, when `check` knows it.
fn retype(drawing: &Drawing, placed: usize, found: &Port) -> Option<Retype> {
    let carry = found.part.strip_prefix("carry ")?.to_owned();
    // The initial value enters by the square of the terminal of the carry on the left edge.
    let left = drawing.ports.iter().find(|port| port.placed == Some(placed) && !port.input && port.part == found.part)?;
    let initial = initial_of(drawing, left)?;
    let type_of = |port: &Port| port.ty.and_then(|ty| drawing.types.get(ty)).cloned();
    let now = type_of(left);
    if !initial.typed || initial.untyped_start {
        return Some(Retype { carry, no_type: crate::NoType::Absent, now });
    }
    let start = match &initial.holds {
        Holds::Wire if !initial.value.contains('.') => {
            let outer = drawing.placed.get(placed)?.body;
            let source = drawing.ports.iter().find(|port| !port.input && port.body == outer && port.name == initial.value);
            // An input can spell the units of the type that the carry writes otherwise (spec 3.3).
            source.and_then(type_of).map(|ty| labcraft_types::with_named_units(&ty))
        }
        _ => initial.literal_type.clone(),
    };
    let no_type = match (start, &now) {
        (Some(start), Some(written)) if start != *written => crate::NoType::Refused(labcraft_check::carry_keeps_its_type(&start, &carry, written)),
        _ => crate::NoType::Offered,
    };
    Some(Retype { carry, no_type, now })
}

/// The name that the body of a loop reads the value of its `notch` under: that of the value, or one that a line
/// gives it (`a = b`, R-4), which the notch does not show. Each has a notch of its own.
fn name_read(drawing: &Drawing, notch: &Port) -> Option<String> {
    let wire = drawing.groups.get(notch.leads?)?.wire.as_ref()?;
    wire.entries.iter().find_map(|entry| entry.as_deref()?.split_once(" -> ").map(|(name, _)| name.to_owned()))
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
        let part = terminal.map(|found| found.part.clone());
        let only_clause = part.as_ref().is_some_and(|part| part.starts_with("in ")) && clauses() < 2;
        // The terminal of a carry on the left edge knows whether the body reads it, the one on the right edge does not.
        let read_inside =
            terminal.is_some_and(|found| drawing.ports.iter().any(|other| other.read && other.placed == Some(placed) && other.part == found.part));
        // Where an outer value enters a loop; an arm has no notch of its own (notation 5.2).
        let notch = port.and_then(|at| drawing.ports.get(at)).filter(|found| found.placed == Some(placed) && first.looping).and_then(|found| {
            // The terminal outside of its square, which has no name, stands for the one inside.
            if found.notch { Some(found) } else { drawing.ports.get(found.facing?).filter(|other| other.notch) }
        });
        let outer = notch.and_then(|found| name_read(drawing, found));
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
            Some(Inline { carry, why: initial_of(drawing, found).and_then(|initial| initial.no_notch.clone()).map(Said::message) })
        });
        let retype = terminal.and_then(|found| retype(drawing, placed, found));
        Some(PartsMenu { structure: node.name.clone(), shape, part, only_clause, read_inside, outer, error, inline, retype })
    }

    /// The entries of the structure itself: its arms, or what a loop can be given (notation 2.6).
    pub fn of_the_structure(&self, placed: usize) -> Vec<Item> {
        let structure = || self.structure.clone();
        let remove = |part: &str| Does::Intent(Intent::RemovePart { structure: structure(), part: part.to_owned() });
        let mut items = Vec::new();
        match &self.shape {
            Shape::Arms { arm, count, value } => {
                items.push(Item::new(Entry::AddArm, Does::AddArm(placed)));
                let Some(arm) = arm else { return items };
                let patterns = FieldKind::Patterns { structure: structure(), arm: arm.clone() };
                items.push(Item::new(Entry::EditPatterns, Does::Part(placed, patterns, arm.clone())).of(shown_arm(arm)));
                if let Some((with, patterns)) = value.clone() {
                    let set = Intent::SetPatterns { structure: structure(), arm: arm.clone(), patterns };
                    items.push(Item::new(Entry::WithItsValue, Does::Intent(set)).checked(with));
                }
                let why = (*count < 2).then(|| says!("It is the only arm: delete the structure instead"));
                items.push(Item::new(Entry::RemoveArm, remove(arm)).of(shown_arm(arm)).greyed(why));
            }
            Shape::Loop { each, parallel, continue_on_error, carries, until } => {
                let field = FieldKind::AddCarry { structure: structure() };
                let why = parallel.then(no_carry_in_parallel);
                items.push(Item::new(Entry::AddCarry, Does::Part(placed, field, "acc = 0".to_owned())).greyed(why));
                if *each {
                    items.push(Item::new(Entry::AddClause, Does::Intent(Intent::AddClause { structure: structure(), over: None })));
                }
                // The `until` of a `for`: added with a hole, removed.
                if *each {
                    items.push(if *until {
                        Item::new(Entry::RemoveUntil, remove("until"))
                    } else {
                        let why = parallel.then(|| says!("A `for parallel` takes no `until` (spec 6.2)"));
                        Item::new(Entry::AddUntil, Does::Intent(Intent::AddUntil { structure: structure(), value: None })).greyed(why)
                    });
                }
                let set = |option: &'static str, on: bool| Does::Intent(Intent::SetOption { structure: structure(), option, on });
                items.push(if *each {
                    let why = (*carries && !parallel).then(|| says!("A `for parallel` takes no carry (spec 6.2): remove its carries first"));
                    Item::new(Entry::Parallel, set("parallel", !parallel)).checked(*parallel).greyed(why)
                } else {
                    Item::new(Entry::ContinueOnError, set("continue_on_error", !continue_on_error)).checked(*continue_on_error)
                });
            }
        }
        items
    }

    /// The entries of the part that the terminal right-clicked stands for, a carry, a clause, a `collect`, a `last`, the
    /// `until`, or of the notch of a value on a loop: what it can become, its type, "Remove …".
    pub fn of_the_part(&self) -> Vec<Item> {
        let Shape::Loop { each, parallel, continue_on_error, .. } = &self.shape else { return Vec::new() };
        let structure = || self.structure.clone();
        let stops = self.error && !each && !continue_on_error;
        let mut items = Vec::new();
        if let Some(Inline { carry, why }) = &self.inline {
            let inline = Intent::InlineCarry { structure: structure(), carry: carry.clone() };
            items.push(Item::new(Entry::MakeNotch, Does::Intent(inline)).warns(passage_warning("carry", "notch", stops)).greyed(why.clone()));
        } else if let Some(part) = &self.part {
            let kind = part.split_once(' ').unwrap_or_default().0;
            for (to, why) in passages_offered(part, *parallel, self.read_inside) {
                let entry = match to {
                    "carry" => Entry::MakeCarry,
                    "collect" => Entry::MakeCollect,
                    _ => Entry::MakeLast,
                };
                let set = Intent::SetPassage { structure: structure(), part: part.clone(), to };
                items.push(Item::new(entry, Does::Intent(set)).warns(passage_warning(kind, to, stops)).greyed(why));
            }
        }
        // The notch of an outer value (#785): the loop carries it from then on.
        if let Some(value) = &self.outer {
            let make = Intent::MakeCarry { structure: structure(), value: value.clone() };
            let why = parallel.then(no_carry_in_parallel);
            items.push(Item::new(Entry::MakeCarry, Does::Intent(make)).warns(passage_warning("", "carry", stops)).greyed(why));
        }
        if let Some(Retype { carry, no_type, now }) = self.retype.clone() {
            items.push(Item::new(Entry::Type, Does::Intent(Intent::PickCarryType { structure: structure(), carry, no_type, now })));
        }
        if let Some(part) = &self.part {
            let remove = Does::Intent(Intent::RemovePart { structure: structure(), part: part.clone() });
            let (entry, name) = match part.split_once(' ') {
                Some(("carry", name)) => (Entry::RemoveCarry, name),
                Some(("in", name)) => (Entry::RemoveClause, name),
                Some(("collect", name)) => (Entry::RemoveCollect, name),
                Some((_, name)) => (Entry::RemoveLast, name),
                None => (Entry::RemoveUntil, ""),
            };
            let why = self.only_clause.then(the_only_clause);
            items.push(Item::new(entry, remove).of(name).greyed(why));
        }
        items
    }
}

/// What the terminal of a part of a loop can become (notation 2.6), "Make it a carry", "Make it a collect", "Make it a last":
/// the other two kinds, none for an `in` clause, and why an entry is greyed, if it is. A `for parallel` takes no carry (spec
/// 6.2); a carry that the body reads becomes neither of the others.
pub(crate) fn passages_offered(part: &str, parallel: bool, read_inside: bool) -> Vec<(&'static str, Option<Said>)> {
    let Some((kind, name)) = part.split_once(' ') else { return Vec::new() };
    if !matches!(kind, "carry" | "collect" | "last") {
        return Vec::new();
    }
    ["carry", "collect", "last"]
        .into_iter()
        .filter(|to| *to != kind)
        .map(|to| {
            let why = if to == "carry" {
                parallel.then(no_carry_in_parallel)
            } else {
                (kind == "carry" && read_inside)
                    .then(|| says!("The body reads the carry `{name}`: a `{to}` has no value of the iteration before", name, to))
            };
            (to, why)
        })
        .collect()
}

/// What changing a part of kind `kind` into `to` does to a `loop` that stops on the first error that a carry holds
/// (spec 6.3, decision of the owner, 2026-11-18): said, not refused.
pub(crate) fn passage_warning(kind: &str, to: &str, stops: bool) -> Option<&'static str> {
    match (stops, kind == "carry", to == "carry") {
        (true, true, false) => Some(en!("This loop no longer stops on the first error: only a carry of an `error` stops it (spec 6.3)")),
        (true, false, true) => Some(en!("This loop will stop on the first error that the carry holds (spec 6.3)")),
        _ => None,
    }
}

/// An arm as a tab writes it: `_` is `other`, `_(err)` `other (err)` (notation 5.2).
fn shown_arm(patterns: &str) -> String {
    let shown = |pattern: &str| labcraft_diagram::other_of(pattern).unwrap_or_else(|| pattern.to_owned());
    patterns.split(", ").map(shown).collect::<Vec<_>>().join(", ")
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
    /// with the next frame. Why not, for the status bar: what the menu says of its entry greyed, or that the selection is not
    /// a structure of that kind.
    pub fn ask_part(&mut self, shown: &crate::Shown, asked: PartAsked) -> Result<(), Said> {
        let Some(drawing) = self.drawing.clone() else { return Err(says!("no function is shown")) };
        let found = self.index.find(&drawing, &shown.selection);
        let arms = crate::arms_shown(&drawing, shown);
        let parts = found.nodes.first().filter(|_| found.nodes.len() == 1).and_then(|&placed| {
            let parts = PartsMenu::of(&drawing, placed, None, None, &|arm| arms.get(arm).copied().unwrap_or(false))?;
            Some(parts.of_the_structure(placed))
        });
        let Some(parts) = parts else { return Err(says!("select one structure")) };
        let (entry, other_kind) = match asked {
            PartAsked::AddArm => (Entry::AddArm, says!("a loop has one body: arms are for a `match`, a `handle` or an `events`")),
            PartAsked::AddCarry => (Entry::AddCarry, says!("a carry is for a `for` or a `loop`")),
            PartAsked::AddClause => (Entry::AddClause, says!("an `in` clause and `parallel` are for a `for`")),
            PartAsked::Parallel => (Entry::Parallel, says!("an `in` clause and `parallel` are for a `for`")),
            PartAsked::ContinueOnError => (Entry::ContinueOnError, says!("`continue_on_error` is for a `loop`")),
        };
        let Some(item) = parts.into_iter().find(|item| item.entry == entry) else { return Err(other_kind) };
        if let Some(why) = item.why {
            return Err(why);
        }
        match item.does() {
            Some(Does::Intent(intent)) => self.queued.push(intent),
            Some(Does::AddArm(placed)) => {
                let intent = self.add_arm(&drawing, placed, &|tab| drawing.tab_shown(&arms, tab));
                self.queued.extend(intent);
            }
            Some(Does::Part(placed, kind, text)) => {
                self.edit_part(placed, kind, text);
            }
            // No other entry of a structure is asked for.
            _ => {}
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

/// The body where a wire from `source` starts, whose inner right edge takes it out: the one that holds the value, or for a terminal inside the
/// edge of a structure, where an outer value enters, that of the loop or of the arm shown.
fn starts_in(drawing: &Drawing, source: &Port, visible: &dyn Fn(Option<usize>) -> bool) -> usize {
    let entered = source.placed.filter(|_| source.notch && source.frame).and_then(|structure| drawing.placed.get(structure));
    let Some(node) = entered else { return source.body };
    let shown = |rank: usize| {
        let tabbed = drawing.arms.iter().position(|arm| arm.structure == node.key && arm.arm == rank);
        tabbed.is_none_or(|tabbed| visible(Some(tabbed)))
    };
    node.holds.iter().enumerate().find(|(rank, _)| shown(*rank)).map_or(source.body, |(_, &body)| body)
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
    let from = starts_in(drawing, source, visible);
    let body = drawing.bodies.get(from).filter(|body| body.each && !body.parallel)?;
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
        .filter(|port| port.body == from && port.input && port.name.starts_with(&next))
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
    pub top: f32,
    pub bottom: f32,
    /// The right of the body, from which a drop is on it, and the heights where it is.
    inner: f32,
    span: (f32, f32),
    /// What it makes.
    pub sign: Sign,
}

/// What the square of a new output on the right edge of a structure shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sign {
    Collect,
    Last,
    /// Of a loop, for an `error` asked from outside ([`crate::asking`]), which goes on the bottom line.
    Carry,
    /// Of an arm, which gives its value as it is; `bottom_line`, the error that its frame draws there, at no height of its own.
    Yield {
        bottom_line: bool,
    },
}

impl Sign {
    /// The lines that it draws in the square, in hundredths from its middle; none in one that is full.
    pub fn lines(self) -> &'static [&'static [(i64, i64)]] {
        match self {
            Sign::Collect => &labcraft_diagram::COLLECT_SIGN,
            Sign::Last => &labcraft_diagram::LAST_SIGN,
            Sign::Carry | Sign::Yield { .. } => &[],
        }
    }

    /// What is written on the edge while the pointer is away from it: `New output`, or the mark of a loop.
    pub fn makes(self) -> String {
        match self {
            Sign::Collect => crate::wiring::passage_marks(&["collect"]),
            Sign::Last => crate::wiring::passage_marks(&["last"]),
            Sign::Carry => crate::wiring::passage_marks(&["carry"]),
            Sign::Yield { .. } => Sign::Yield { bottom_line: false }.says().to_owned(),
        }
    }

    /// What is said beside the pointer, with what Alt does.
    pub fn says(self) -> &'static str {
        match self {
            Sign::Collect => tl!("≡ collect. Alt: ⇥ last value"),
            Sign::Last => tl!("⇥ last value"),
            Sign::Carry => tl!("↻ carry"),
            Sign::Yield { bottom_line: true } => tl!("New output, on the bottom line"),
            Sign::Yield { .. } => tl!("New output"),
        }
    }
}

impl OutEdge {
    /// Whether a drop at `at` is on it.
    pub fn holds(&self, at: Pos2, reach: f32) -> bool {
        (self.inner - reach..=self.x + reach).contains(&at.x) && (self.span.0..=self.span.1).contains(&at.y)
    }

    /// How far it is from `at`, across, in units: none between the body and the edge of its structure.
    pub fn away(&self, at: Pos2) -> f32 {
        (self.inner - at.x).max(at.x - self.x).max(0.0)
    }
}

/// Where the value of a wire goes out: the body of a loop, or an arm shown, that holds it or that it enters.
struct Out<'d> {
    body: &'d labcraft_diagram::BodyDrawn,
    /// Its structure, by its index in [`Drawing::placed`].
    owner: usize,
    node: &'d labcraft_diagram::Placed,
}

/// What a wire carries: the value of an output, and the path of the field that it takes of it ("Take a field ▸"), none for the value itself.
pub(crate) type Carried<'a> = (&'a Port, Option<&'a str>);

/// That of a wire from `source`. A `collect` reads a value of the loop body itself: one from an arm or an inner loop is taken out by a wire; a
/// `yield`, a value of the arm itself (#380). An outer value that enters there is taken out as one of theirs.
fn goes_out<'d>(drawing: &'d Drawing, (source, field): Carried<'_>, visible: &dyn Fn(Option<usize>) -> bool) -> Option<Out<'d>> {
    // A field of an outer value (`s.low`) is no value to take out.
    if source.input || source.name.is_empty() || (source.notch && source.name.contains('.')) {
        return None;
    }
    // An arm yields no path: a wire of a field makes nothing there.
    let from = starts_in(drawing, source, visible);
    let body = drawing.bodies.get(from).filter(|body| body.looping || !body.arm.is_empty() && field.is_none())?;
    let owner = body.owner?;
    let node = drawing.placed.get(owner).filter(|node| !node.name.is_empty())?;
    // Its structure shown, and in tabs, the arm shown.
    let within = drawing.ports.iter().find(|port| port.placed == Some(owner)).and_then(|port| port.within);
    let tabbed = || {
        let rank = node.holds.iter().position(|&held| held == from);
        drawing.arms.iter().position(|arm| arm.structure == node.key && Some(arm.arm) == rank)
    };
    let shown = visible(within) && (body.looping || tabbed().is_none_or(|tabbed| visible(Some(tabbed))));
    shown.then_some(Out { body, owner, node })
}

/// The edge of [`OutEdge`] for a wire from `source`, a value of the body of a loop or of an arm itself, shown: what
/// [`edge_drop`] makes there, off the corner of an `until`, which has its own mark; `alt` a `last` in place of a `collect`.
pub(crate) fn out_edge(drawing: &Drawing, carried: Carried<'_>, alt: bool, visible: &dyn Fn(Option<usize>) -> bool) -> Option<OutEdge> {
    let Out { body, owner, node } = goes_out(drawing, carried, visible)?;
    let units = |value: i64| value as f32 / 100.0;
    let (span, inner, x) = (heights_of_the_edge(drawing, body, node), units(body.frame.0 + body.frame.2), units(node.x + node.width));
    // Where a square can stand on it, above the round corner.
    let stands = takes_heights(drawing, node).then(|| right_edge(drawing, owner, None)).flatten();
    let (top, bottom) = stands.map_or(span, |((_, top, bottom), _)| (units(top), units(bottom - labcraft_diagram::style::radius())));
    let sign = match (body.looping, alt) {
        (false, _) => Sign::Yield { bottom_line: goes_on_the_bottom_line(drawing, owner, carried.0) },
        (true, true) => Sign::Last,
        (true, false) => Sign::Collect,
    };
    Some(OutEdge { x, top, bottom, inner, span, sign })
}

/// The heights, in units, where a drop is on the right edge of the structure `node` of `body`: beside the body, or where an output takes the height
/// of its drop, along the whole edge, its header too, as on the left.
fn heights_of_the_edge(drawing: &Drawing, body: &labcraft_diagram::BodyDrawn, node: &labcraft_diagram::Placed) -> (f32, f32) {
    let (_, y, _, height) = body.frame;
    let (y, height) = if takes_heights(drawing, node) { (node.y, node.height) } else { (y, height) };
    (y as f32 / 100.0, (y + height) as f32 / 100.0)
}

/// The height that an output of the value of `end`, or asked by that input, dropped at the height `at`, in units, takes on the right edge of the
/// structure `structure`, from the origin of its frame, by the rules of the left edge ([`crate::entering::room`]); none where no entry of `layout`
/// holds it.
pub(crate) fn height_of_a_drop(drawing: &Drawing, structure: usize, end: &Port, at: f32) -> Option<i64> {
    let node = drawing.placed.get(structure).filter(|node| takes_heights(drawing, node))?;
    if goes_on_the_bottom_line(drawing, structure, end) {
        return None;
    }
    let ((_, top, bottom), taken) = right_edge(drawing, structure, None)?;
    let origin = node.corner().1;
    let (range, others) = crate::entering::room((top, bottom), &taken, origin);
    Some(crate::edge::nearest_free_within((at - origin as f32 / 100.0).round() as i64, range, &others))
}

/// The middle of the square that a wire of `carried` dropped at `at`, on no terminal, would make on the right edge of a structure, in units; none
/// when it makes none, or one whose height the placement chooses.
pub(crate) fn exit(drawing: &Drawing, carried: Carried<'_>, at: Pos2, reach: f32, visible: &dyn Fn(Option<usize>) -> bool) -> Option<Pos2> {
    let y = match edge_drop(drawing, carried, at, reach, false, visible)? {
        crate::Intent::AddCollect { y, .. } | crate::Intent::AddYield { y, .. } => y?,
        _ => return None,
    };
    let Out { node, .. } = goes_out(drawing, carried, visible)?;
    Some(Pos2::new((node.x + node.width) as f32 / 100.0, node.corner().1 as f32 / 100.0 + y as f32))
}

/// Where a wire from `source` dropped at `at`, on no terminal, adds a part (notation 2.6): in the corner of the inner right
/// edge of a `for` above its error register, a wire of a `bool`, its `until`; elsewhere on the inner right edge of a loop
/// that holds the value or that it enters, a `collect`, or a `last` with `alt`; on that of an arm shown, a `yield`; both at the height of the drop
/// where `layout` can hold it. What a left edge takes is in [`crate::entering`].
pub(crate) fn edge_drop(
    drawing: &Drawing,
    (source, field): Carried<'_>,
    at: Pos2,
    reach: f32,
    alt: bool,
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<crate::Intent> {
    let Out { body, owner, node } = goes_out(drawing, (source, field), visible)?;
    if let Some((structure, _)) = until_corner(drawing, source, at, reach, visible) {
        return Some(crate::Intent::AddUntil { structure, value: Some(source.name.clone()) });
    }
    let right = (body.frame.0 + body.frame.2) as f32 / 100.0;
    // An arm has no box (notation 5.2): its edge is that of its structure, a margin past it.
    let wall = if body.looping { right } else { right.max((node.x + node.width) as f32 / 100.0) };
    let (top, bottom) = heights_of_the_edge(drawing, body, node);
    if !(right - reach..=wall + reach).contains(&at.x) || !(top..=bottom).contains(&at.y) {
        return None;
    }
    let value = field.map_or_else(|| source.name.clone(), |field| format!("{}.{field}", source.name));
    let (structure, y) = (node.name.clone(), height_of_a_drop(drawing, owner, source, at.y));
    Some(if body.looping {
        crate::Intent::AddCollect { structure, value, last: alt, y }
    } else {
        crate::Intent::AddYield { structure, arm: body.arm.clone(), value, y }
    })
}
