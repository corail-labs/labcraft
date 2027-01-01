//! Where quick insertion opens and from what (notation 2.6), and the drop of a function dragged from the panel `Palette`
//! (2.5): the canvas says where the node falls and what wire it comes with; the host shows the list and makes the
//! commands (`node.add`, `constant.add`, `wire.connect` in one `commands.batch`).

use std::sync::{Arc, OnceLock};

use egui::Pos2;
use labcraft_diagram::{CallBlock, Drawing, Holds};

use crate::insertion::{Catalog, Wanted};
use crate::{Canvas, Shown, select, wiring};

/// What quick insertion is opened from (notation 2.6).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    /// Space on the empty canvas, or with several nodes selected: the whole list.
    Nothing,
    /// A wire from this terminal, as a command names it: dropped on the empty canvas, or Space on the terminal in focus
    /// or while it is drawn from the keyboard. From an output, the node takes it at an input; drawn back from an input,
    /// the node gives it at an output, which replaces what the input holds.
    /// `arm`: the arm of a `yield`, by its patterns, which `wire.connect` takes with its name (commands.md 9.2).
    Terminal { name: String, arm: Option<String>, wanted: Wanted, replace: bool },
    /// Space with one node selected (autopatch): its first output, which the first input of the new node that takes it
    /// is wired to.
    Node { name: String, wanted: Wanted },
    /// Space with a wire selected, or "Insert a node…" on it: the node goes into it (`node.add` with `into`). `middle`: where
    /// it was right-clicked, in units of its frame, off the grid; the middle of the node falls there, whose corner
    /// [`centred`] gives once its size is known.
    Wire { name: String, wanted: Wanted, middle: Option<(i64, i64)> },
}

impl Source {
    /// A wire from the terminal `port` of the drawing, or back from it: none for one that a wire cannot start from.
    pub(crate) fn of_port(drawing: &Drawing, port: usize) -> Option<Source> {
        let wanted = Wanted::of_port(drawing, port)?;
        let port = drawing.ports.get(port)?;
        let replace = port.input && matches!(port.holds, Holds::Wire | Holds::Constant(_));
        Some(Source::Terminal { name: port.name.clone(), arm: crate::fields::arm_of(port), wanted, replace })
    }

    /// The wire of `group` that a node goes into, to the reader nearest to `near`, among the branches that `found` selects
    /// when it does not select them all: none where no node goes ([`into_name`]).
    fn of_wire(drawing: &Drawing, found: &select::Found, group: usize, near: Option<Pos2>, middle: Option<(i64, i64)>) -> Option<Source> {
        let wire = drawing.groups.get(group)?.wire.as_ref()?;
        let some = found.branches.get(&group);
        let name = nearest_entry(wire, near, |reader| some.is_none_or(|some| some.contains(&reader)))?;
        Some(Source::Wire { name, wanted: Wanted::of_wire(drawing, group)?, middle })
    }
}

/// Quick insertion, as the canvas opens it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quick {
    /// Where the node falls, in units of its frame (its `node … at`), on the grid of 8; none to place it automatically, as a
    /// node that goes into a wire is without a `middle`, and one for an input that has a structure beside it.
    pub at: Option<(i64, i64)>,
    /// The frame it falls in, under the point where the list opens: an arm or a loop body, or the body of the function.
    pub within: crate::InFrame,
    /// Where the list opens, on the screen.
    pub screen: Pos2,
    pub source: Source,
    /// A right-click opened it: "Paste" is at its bottom (notation 2.7).
    pub paste: bool,
    /// The bends of a wire by clicks, which the node chosen keeps (notation 2.7, "A wire by clicks"), and where a branch
    /// starts (notation 2.4).
    pub bends: Option<Bends>,
    /// The open wire that the wire was taken up from (notation 2.7, "An open wire"): the node chosen removes it first, in
    /// the same step.
    pub open: Option<crate::OpenEnd>,
    /// "Leave the wire open", at the bottom of the list (notation 2.7): the wire left open where the list opens. None for
    /// a list that no wire opened, from an input, or outside the frame of the value.
    pub leave: Option<crate::Leave>,
}

/// The bends of a wire by clicks that the list keeps: `wire.route` after the wire, one per frame (commands.md 9.11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bends {
    /// The value of the wire, as `wire.route` names it; empty for a wire drawn back from an input, whose value the new node
    /// gives.
    pub value: String,
    /// By frame, from the value down to its reader: the structure that the wire goes into from that frame, none in the
    /// frame of the reader, and the points, in units of that frame.
    pub frames: Vec<FrameBends>,
    /// How many the file cannot keep where the wire goes: said once the insertion is done.
    pub left_out: usize,
}

impl Bends {
    /// What the node chosen keeps of `wiring`, when it goes in the frame `body`, the reader of the wire or its source: the
    /// bends, or the start of a branch that has none. None for another wire.
    pub(crate) fn of(drawing: &Drawing, wiring: &wiring::Wiring, body: usize) -> Option<Bends> {
        let port = drawing.ports.get(wiring.from)?;
        let (source, reader) = if port.input { (body, port.body) } else { (port.body, body) };
        let (frames, left_out) =
            if wiring.bends.is_empty() { (vec![wiring.start_to(drawing, port.group?, reader)?], 0) } else { wiring.frames(drawing, source, reader) };
        Some(Bends { value: if port.input { String::new() } else { port.value.clone() }, frames, left_out })
    }
}

/// The bends of a wire in one frame: the structure that it goes into from there, none in the frame of its reader, and
/// the points, in units of that frame.
pub type FrameBends = (Option<String>, Vec<(i64, i64)>);

/// A function dragged from the panel `Palette`: the catalog and its entry, by its index, for its ghost and the wire it
/// can go into (notation 2.5).
#[derive(Clone, Debug)]
pub struct Dragged {
    pub catalog: Arc<Catalog>,
    pub entry: usize,
    /// Its block, as `functions.block` draws it, once the host has its reply: the ghost is a dashed box until then, and
    /// stays one when the reply gives no block. The frame never waits for it (architecture 12.7).
    pub block: Arc<OnceLock<CallBlock>>,
}

impl Dragged {
    /// The entry dragged, its block not there yet.
    pub fn new(catalog: Arc<Catalog>, entry: usize) -> Dragged {
        Dragged { catalog, entry, block: Arc::new(OnceLock::new()) }
    }
}

impl Quick {
    /// Quick insertion from `source`, and nothing else with it.
    fn new(source: Source, at: Option<(i64, i64)>, within: crate::InFrame, screen: Pos2) -> Quick {
        Quick { at, within, screen, source, paste: false, bends: None, open: None, leave: None }
    }
}

/// The corner of a node of `size` whose middle is at `middle`, in units, on the grid of 8: as a function dragged from the
/// panel `Palette` falls (notation 2.5).
pub fn centred(middle: (i64, i64), size: egui::Vec2) -> (i64, i64) {
    crate::moving::snapped(egui::vec2(middle.0 as f32, middle.1 as f32) - size / 2.0)
}

/// The grid of a gesture (notation 2.4).
const GRID: f32 = 8.0;
/// How far to the right of what it comes from a node falls, in units.
const BESIDE: f32 = 48.0;

/// Where a node falls beside `start`, the point that its wire starts from: to its right for a value, to its left for what
/// gives an input its value.
fn beside(port: &labcraft_diagram::Port, start: Pos2) -> Pos2 {
    if port.input { start - egui::vec2(BESIDE * 3.0, 0.0) } else { start + egui::vec2(BESIDE, 0.0) }
}

/// A point of the canvas, in units, as a `node … at` of the frame of the function, on the grid.
pub(crate) fn frame_point(drawing: &Drawing, unit: Pos2) -> (i64, i64) {
    let origin = drawing.bodies.first().map_or((0, 0), |body| body.origin);
    let snap = |value: f32| ((value / GRID).round() * GRID) as i64;
    (snap(unit.x - origin.0 as f32 / 100.0), snap(unit.y - origin.1 as f32 / 100.0))
}

/// The terminal that gives the value that a command names `from`, by its index in [`Drawing::ports`].
fn port_named(drawing: &Drawing, from: &str) -> Option<usize> {
    let of_node = |port: &labcraft_diagram::Port| {
        let node = port.placed.and_then(|placed| drawing.placed.get(placed))?;
        (from.strip_prefix(node.name.as_str())?.strip_prefix('.')? == port.caption).then_some(())
    };
    drawing.ports.iter().position(|port| !port.input && !port.name.is_empty() && (port.name == from || of_node(port).is_some()))
}

impl Canvas {
    /// Quick insertion at `unit`, from nothing: the whole list, the node in the frame under it.
    pub(crate) fn quick_at(&self, drawing: &Drawing, visible: &dyn Fn(Option<usize>) -> bool, unit: Pos2, paste: bool) -> Quick {
        let (within, at) = self.frame_under(drawing, visible, unit);
        Quick { paste, ..Quick::new(Source::Nothing, Some(at), within, self.screen_of(unit)) }
    }

    /// The frame that a node from the terminal `port` falls in at `unit`, and its place there: for a value, one that sees it;
    /// for an input, one that it sees, and no place when that is not the frame under the point.
    fn frame_for(
        &self,
        drawing: &Drawing,
        visible: &dyn Fn(Option<usize>) -> bool,
        port: &labcraft_diagram::Port,
        unit: Pos2,
    ) -> (crate::InFrame, Option<(i64, i64)>, usize) {
        if port.input {
            return self.frame_seen_from(drawing, visible, unit, port.body);
        }
        let (within, at, body) = self.frame_seeing(drawing, visible, unit, port.body);
        (within, Some(at), body)
    }

    /// "Add a node…" on the terminal `port`, or on a notch, for the value that enters there (notation 2.6): the node falls
    /// where Space on it puts it. None where no wire starts.
    pub(crate) fn quick_from(&self, drawing: &Drawing, visible: &dyn Fn(Option<usize>) -> bool, port: usize) -> Option<Quick> {
        let clicked = drawing.ports.get(port)?;
        let start = wiring::centre(clicked);
        let from = wiring::start_of(drawing, port, visible)?;
        let source = Source::of_port(drawing, from)?;
        let port = drawing.ports.get(from)?;
        let unit = beside(port, start);
        let (within, at, _) = self.frame_for(drawing, visible, port, unit);
        Some(Quick::new(source, at, within, self.screen_of(unit)))
    }

    /// "Insert a node…" on the wire of `group` right-clicked at `at`, `found` selected (notation 2.6): its middle falls there.
    pub(crate) fn quick_into(&self, drawing: &Drawing, found: &select::Found, group: usize, at: Pos2) -> Option<Quick> {
        let body = drawing.groups.get(group)?.wire.as_ref()?.body;
        let origin = drawing.bodies.get(body)?.origin;
        let middle = ((at.x - origin.0 as f32 / 100.0).round() as i64, (at.y - origin.1 as f32 / 100.0).round() as i64);
        let source = Source::of_wire(drawing, found, group, Some(at), Some(middle))?;
        Some(Quick::new(source, None, crate::InFrame::default(), self.screen_of(at)))
    }

    /// "Branch to a new node…" on the wire of `group` right-clicked at `at` (notation 2.6): the branch starts at the point of
    /// the grid nearest to the click, and the node falls to the right of it, under the wire.
    pub(crate) fn quick_branch(&self, drawing: &Drawing, visible: &dyn Fn(Option<usize>) -> bool, group: usize, at: Pos2) -> Option<Quick> {
        let wire = drawing.groups.get(group)?.wire.as_ref()?;
        // The value by the name that its terminal has, which the new wire takes.
        let own = wiring::source_of_group(drawing, group);
        let from = own.or_else(|| wiring::entering(drawing, group))?;
        let value = own.and_then(|own| drawing.ports.get(own)).map_or(&wire.value, |port| &port.value).clone();
        let source = Source::of_port(drawing, from)?;
        let unit = at + egui::vec2(BESIDE, BESIDE);
        let (within, place, body) = self.frame_seeing(drawing, visible, unit, wire.body);
        let start = wiring::Wiring::start_of_branch(drawing, from, group, at, crate::wire_reach(self.viewport.zoom), body);
        let bends = start.map(|start| Bends { value, frames: vec![start], left_out: 0 });
        Some(Quick { bends, ..Quick::new(source, Some(place), within, self.screen_of(unit)) })
    }

    /// The structure whose arms come with the first wire on `to` (notation 2.7), as a command names it: `to`, as
    /// `wire.connect` names it without `arm`, is the hole of a `match` whose only arm is still `other`. None for any other
    /// input.
    pub fn first_wire_of(&self, to: &str) -> Option<String> {
        let drawing = self.drawing.as_ref()?;
        let port = drawing.ports.iter().find(|port| port.input && !port.frame && port.name == to && port.holds == Holds::Hole)?;
        let node = drawing.placed.get(port.placed?)?;
        let [arm] = node.holds.as_slice() else { return None };
        let alone = drawing.bodies.get(*arm).is_some_and(|body| body.arm == "_" && !body.events);
        (alone && !node.name.is_empty()).then(|| node.name.clone())
    }

    /// The value that a command names `from`, with its type: none when no wire starts from it.
    pub fn value_named(&self, from: &str) -> Option<Wanted> {
        let drawing = self.drawing.as_ref()?;
        Wanted::of_port(drawing, port_named(drawing, from)?)
    }

    /// The name that the value that a command names `from` has: `y` for `y.result`, as a command names it when two values of
    /// one body are named `y` (commands.md 9.2). None for an output without a name.
    pub fn name_of_value(&self, from: &str) -> Option<String> {
        let drawing = self.drawing.as_ref()?;
        let port = drawing.ports.get(port_named(drawing, from)?)?;
        (!port.value.is_empty()).then(|| port.value.clone())
    }

    /// The title of the node that gives the value that a command names `from`: for a call, the function as the text writes it
    /// (`core.lt`). None for an input of the function.
    pub fn title_of_value(&self, from: &str) -> Option<String> {
        let drawing = self.drawing.as_ref()?;
        let placed = drawing.ports.get(port_named(drawing, from)?)?.placed?;
        Some(drawing.groups.get(self.grid.group_of(placed)?)?.title.clone())
    }

    /// The names that a name given by a gesture leaves (N-14): those that the drawing shows, those that a line binds and
    /// the drawing does not show, the elements, the libraries that the file imports, and the types of its library but the opaque
    /// ones.
    pub fn names_taken(&self) -> std::collections::BTreeSet<String> {
        self.drawing.as_ref().map(|drawing| crate::signature::names_taken(drawing)).unwrap_or_default()
    }

    /// Quick insertion from what the canvas holds (notation 2.6): the wire drawn from the keyboard, the terminal in
    /// focus, the one node selected (autopatch, when `autopatch` is on), the wire selected, else nothing; the node falls
    /// under `pointer` when it is on the canvas, else at the focus. None without a drawing.
    pub fn quick_insert(&mut self, shown: &Shown, autopatch: bool, pointer: Option<Pos2>) -> Option<Quick> {
        let drawing = self.drawing.clone()?;
        let rect = self.rect;
        let arms = crate::arms_shown(&drawing, shown);
        let visible = |within: Option<usize>| within.is_none_or(|arm| arms.get(arm).copied().unwrap_or(false));
        let to_screen = |unit: Pos2| rect.min + (unit.to_vec2() - self.viewport.origin) * self.viewport.zoom;
        let unit_of = |at: Pos2| (self.viewport.origin + (at - rect.min) / self.viewport.zoom).to_pos2();
        // The notch selected: the value that enters there.
        if let Some(notch) = self.notch_focus.filter(|_| self.wiring.is_none() && self.port_focus.is_none()) {
            return self.quick_from(&drawing, &visible, notch);
        }
        // A wire drawn by clicks or from the keyboard, or the terminal in focus.
        let from = self.wiring.as_ref().map(|wiring| wiring.from).or(self.port_focus);
        if let Some((index, port)) = from.and_then(|at| drawing.ports.get(at).map(|port| (at, port))) {
            // A terminal whose type is not known keeps the wire being drawn.
            let source = Source::of_port(&drawing, index)?;
            let Some(wiring) = self.wiring.take() else { return self.quick_from(&drawing, &visible, index) };
            // From a notch, from there.
            let centre = wiring.start.unwrap_or_else(|| wiring::centre(port));
            // At the pointer once it has left the terminal, as a wire by clicks has it, in the frame under it; else beside the
            // terminal, in a frame that sees its value.
            let led = Some(wiring.at).filter(|at| wiring.pointer && at.distance(centre) > wiring::SNAP);
            let unit = led.unwrap_or_else(|| beside(port, centre));
            let (within, at, body) = match led {
                Some(at) => {
                    let (within, at, body) = self.frame_body(&drawing, &visible, at);
                    (within, Some(at), body)
                }
                None => self.frame_for(&drawing, &visible, port, unit),
            };
            let open = wiring.open.as_ref().map(|open| open.end.clone());
            let leave = at.and_then(|at| wiring.leave(&drawing, body, at).ok()).map(|(leave, _)| leave);
            let bends = Bends::of(&drawing, &wiring, body);
            return Some(Quick { bends, open, leave, ..Quick::new(source, at, within, to_screen(unit)) });
        }
        let found = self.index.find(&drawing, &shown.selection);
        let under = pointer.filter(|at| rect.contains(*at)).map(unit_of);
        // One wire selected: into it, the reader nearest to where it was clicked, among those of the branches selected.
        if found.nodes.is_empty() && found.groups.len() == 1 {
            let group = found.groups.first().copied()?;
            let near = self.pinned.filter(|(pinned, _)| *pinned == group).map(|(_, at)| at).or(under);
            let source = Source::of_wire(&drawing, &found, group, near, None)?;
            return Some(Quick::new(source, None, crate::InFrame::default(), near.map_or(rect.center(), to_screen)));
        }
        // One node selected: autopatch from its first output, the node to its right, in a frame that sees its value.
        if autopatch
            && found.groups.is_empty()
            && found.nodes.len() == 1
            && let Some(placed) = found.nodes.first()
            && let Some(node) = drawing.placed.get(*placed)
        {
            let unit = Pos2::new((node.x + node.width) as f32 / 100.0 + BESIDE, node.y as f32 / 100.0);
            let (within, at, _) = self.frame_seeing(&drawing, &visible, unit, node.body);
            // Not a value that a structure gives its body, which the frame around it does not see.
            let output = drawing
                .ports
                .iter()
                .position(|port| port.placed == Some(*placed) && !port.input && !port.order && !port.frame && !port.name.is_empty());
            let source = output
                .and_then(|output| Some(Source::Node { name: drawing.ports.get(output)?.name.clone(), wanted: Wanted::of_port(&drawing, output)? }))
                .unwrap_or(Source::Nothing);
            return Some(Quick::new(source, Some(at), within, to_screen(unit)));
        }
        // The whole list, under the pointer, else at the focus, else in the middle of the view.
        let focus = select::focus_rect(&drawing, &found).map(|area| area.center());
        let unit = under.or(focus).unwrap_or_else(|| unit_of(rect.center()));
        Some(self.quick_at(&drawing, &visible, unit, false))
    }

    /// The value of a variadic parameter or the element of an array in focus, as `input.remove_value` names it, and the
    /// label of its step, in English: Delete removes it, and the values after it move up (notation 2.6).
    pub fn value_in_focus(&self) -> Option<(String, String)> {
        let drawing = self.drawing.as_ref()?;
        crate::values::remove_one(drawing, self.port_focus?).map(|(name, label)| (name, label.english()))
    }

    /// The input in focus when it holds a constant, as `input.clear_constant` names it, with the arm of a `yield`: Delete
    /// takes the constant out (notation 2.6).
    pub fn constant_in_focus(&self) -> Option<(String, Option<String>)> {
        let drawing = self.drawing.as_ref()?;
        let port = self.port_focus.and_then(|at| drawing.ports.get(at))?;
        (port.input && matches!(port.holds, Holds::Constant(_)) && (port.never.is_empty() || port.is_no_input()) && !port.name.is_empty())
            .then(|| (port.name.clone(), crate::fields::arm_of(port)))
    }

    /// The input in focus when it names an element, or holds a value or a constant there by mistake, as
    /// `input.set_element` names it: Delete clears it to the hole `?` (#525).
    pub fn element_in_focus(&self) -> Option<String> {
        let drawing = self.drawing.as_ref()?;
        let found = crate::naming::of_port(drawing, self.port_focus?).and_then(|at| drawing.element_inputs.get(at))?;
        crate::naming::clearable(drawing, found).then(|| found.to.clone())
    }

    /// The wires that Delete on a terminal removes (notation 2.6): of a terminal of the frame (`input x`, `output y`) or
    /// of the terminal in focus, as `wire.disconnect` names them. An input of a node, or an output of the function, has
    /// its one wire; an output of a node, or an input of the function, every wire of its value, in the structures that it
    /// enters too, as Ctrl and a drag takes them. An input that holds a constant has none, even a `next`, which the drawing
    /// joins to its constant by a line. A notch has none: the wires of its group are those of its value outside the structure.
    pub fn wires_of_terminal(&self, terminal: Option<&str>) -> Vec<labcraft_types::WireName> {
        let Some(drawing) = self.drawing.as_ref() else { return Vec::new() };
        let port = match terminal {
            Some(name) => drawing.ports.iter().position(|port| port.frame && port.placed.is_none() && port.name == name),
            None => self.port_focus,
        };
        let has_none = |port: &labcraft_diagram::Port| port.notch || (port.input && matches!(port.holds, Holds::Constant(_)));
        let Some((at, port)) = port.and_then(|at| Some((at, drawing.ports.get(at)?))).filter(|(_, port)| !has_none(port)) else { return Vec::new() };
        let wire_of = |group: usize| drawing.groups.get(group).and_then(|group| group.wire.as_ref());
        if !port.input {
            return wiring::groups_of(drawing, at).into_iter().filter_map(wire_of).flat_map(|wire| wire.named.iter().cloned()).collect();
        }
        let Some(wire) = port.group.and_then(wire_of) else { return Vec::new() };
        let end = wiring::drawn_end(drawing, port);
        wire.named
            .iter()
            .filter(|named| named.wire.rsplit_once("->").is_some_and(|(_, to)| to.trim() == end || to.trim() == port.name))
            .cloned()
            .collect()
    }

    /// While a function from the panel `Palette` is dragged over the canvas: where it would fall, in units of the canvas,
    /// and the wire under the pointer that it would go into, by its group and its name (notation 2.5). `into` off, it goes
    /// into none (the setting "inserting into a wire", 2.6). Over the notifier of an arm, whatever the function, that wire:
    /// no node goes into it, and the drop asks `node.add`, whose refusal the host shows as for any drop into a wire that
    /// the command refuses (commands.md 9.2; #683).
    pub(crate) fn dragged_over(&self, dragged: &Dragged, unit: Pos2, wire_under: Option<usize>, into: bool) -> Option<WireUnder> {
        let drawing = self.drawing.as_ref()?;
        let entry = dragged.catalog.entries.get(dragged.entry)?;
        let group = wire_under.filter(|_| into)?;
        let wire = drawing.groups.get(group)?.wire.as_ref()?;
        let rank = nearest_reader(wire, unit, |_| true);
        if let Some(name) = rank.and_then(|rank| wire.arm_sources.get(rank).cloned().flatten()) {
            return Some(WireUnder { group, name, source: true });
        }
        let wanted = Wanted::of_wire(drawing, group)?;
        if !dragged.catalog.goes_into(entry, &wanted) {
            return None;
        }
        // A wire that no node goes into keeps the name that `layout` gives it: the command refuses the drop, and says why.
        let name = nearest_entry(wire, Some(unit), |_| true).or_else(|| wire.entries.get(rank?).cloned().flatten())?;
        Some(WireUnder { group, name, source: false })
    }
}

/// The wire under a function dragged from the panel `Palette`, which the drop names in `node.add` with `into`.
pub(crate) struct WireUnder {
    /// Its group in the drawing.
    pub group: usize,
    /// Its name, as the commands name it, at the reader nearest to the pointer.
    pub name: String,
    /// Whether it is the notifier of an arm, which no node goes into: neither lit nor marked, and the command refuses the
    /// drop (#683).
    pub source: bool,
}

/// The wire to the reader `rank` as `node.add` takes it in `into` (commands.md 9.2): none where no node goes, the notifier of
/// an arm, the `next` of a carry and the edge of a structure that an outer value crosses, nor for a `yield` that only its
/// arm tells apart, which `into` does not take.
fn into_name(wire: &labcraft_diagram::WireOf, rank: usize) -> Option<&str> {
    let named = &wire.branches.get(rank)?.as_ref().filter(|branch| branch.unread.is_none())?.wire;
    let (_, end) = named.wire.rsplit_once("->")?;
    (named.arm.is_none() && end.split('.').nth(1) != Some("next")).then_some(named.wire.as_str())
}

/// The reader of the wire nearest to `near` (in units) among those with a name of their own, by its rank. On a stretch
/// that several readers share, one that a node goes into (#683).
fn nearest_reader(wire: &labcraft_diagram::WireOf, near: Pos2, among: impl Fn(usize) -> bool) -> Option<usize> {
    wire.readers
        .iter()
        .zip(&wire.entries)
        .enumerate()
        .filter(|(rank, (_, entry))| entry.is_some() && among(*rank))
        .map(|(rank, ((_, path), _))| (distance(path, near), into_name(wire, rank).is_none(), rank))
        .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
        .map(|(_, _, rank)| rank)
}

/// The name of the wire that a node goes into ([`into_name`]), to the reader nearest to `near` (in units) `among` those of the
/// wire: none when no node goes to that one. Without a point, the first reader that a node goes to.
pub(crate) fn nearest_entry(wire: &labcraft_diagram::WireOf, near: Option<Pos2>, among: impl Fn(usize) -> bool) -> Option<String> {
    match near.and_then(|near| nearest_reader(wire, near, &among)) {
        Some(rank) => into_name(wire, rank),
        None => (0..wire.readers.len()).filter(|&rank| among(rank)).find_map(|rank| into_name(wire, rank)),
    }
    .map(str::to_owned)
}

/// The distance from a point, in units, to a path in hundredths.
fn distance(path: &[(i64, i64)], at: Pos2) -> f32 {
    let point = |(x, y): (i64, i64)| Pos2::new(x as f32 / 100.0, y as f32 / 100.0);
    path.windows(2)
        .filter_map(|pair| match pair {
            [a, b] => Some(segment_distance(point(*a), point(*b), at)),
            _ => None,
        })
        .fold(f32::INFINITY, f32::min)
}

fn segment_distance(a: Pos2, b: Pos2, at: Pos2) -> f32 {
    let along = b - a;
    let length = along.length_sq();
    let t = if length > 0.0 { ((at - a).dot(along) / length).clamp(0.0, 1.0) } else { 0.0 };
    (a + along * t).distance(at)
}
