//! The tool of two points (notation 2.7, "A structure in two points"): a structure chosen in the list of quick insertion
//! or in the panel `Palette` is drawn from corner to corner, around the nodes that its rectangle touches. The frame
//! previewed, the nodes it takes and its growth come from `labcraft_diagram::surrounding` (architecture 15.2), which
//! gives the place and the size that the host sends with `structure.surround`; nothing is written before the second corner.
//! A drag of a structure from `Palette` shows the same preview, at the default size.

use std::collections::BTreeSet;

use egui::{PointerButton, Pos2, Rect, Response, Ui, Vec2};
use kit_i18n::{says, tf, tn};
use labcraft_diagram::{Drawing, Head, StructureKind, Surrounding};

use crate::frames::in_frame_of;
use crate::paint::{Over, Painted};
use crate::pixels::Scale;
use crate::signature::names_taken;
use crate::sources::in_front;
use crate::{Canvas, Frame, InFrame, Input, Intent, Theme, names_of, style, wiring};

/// The default size of a structure, in units (notation 2.7): it grows to what its title and its tabs need.
const DEFAULT_SIZE: Vec2 = Vec2::new(160.0, 96.0);
/// A press that moves less than this before its release is a click, in points (notation 2.7).
const CLICK_REACH: f32 = 4.0;
/// Two clicks this near one another, in points, are a double-click on one corner *(proposed)*: those of egui.
const DOUBLE_REACH: f32 = 6.0;
/// The mark of the structure beside the cross, in points *(proposed)*: its side, and how far it stands.
const MARK_SIDE: f32 = 16.0;
const MARK_BESIDE: Vec2 = Vec2::new(18.0, 16.0);

/// A structure to draw on the canvas.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewStructure {
    /// Its kind, its title and its tabs, for the preview.
    pub head: Head,
    /// The wire it was chosen from, which it takes in place of its hole: the value as a command names it, or for an
    /// `events` the source of its arm (`level(x)`). None for a hole.
    pub reads: Option<String>,
    /// That value alone, as a command names it (`level`), for the host to make the structure again on another drawing; none for
    /// a hole and for a `loop`.
    pub from: Option<String>,
}

impl NewStructure {
    /// One that starts from a hole, wired afterwards; the names it gives leave those `taken` ([`Canvas::names_taken`]).
    pub fn of_a_hole(kind: StructureKind, taken: &BTreeSet<String>) -> NewStructure {
        NewStructure { head: Head::of_a_hole(kind, taken), reads: None, from: None }
    }
}

/// A corner put: where, in units, and in which frame.
#[derive(Clone, Debug, PartialEq)]
struct Corner {
    unit: Pos2,
    within: InFrame,
    body: usize,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum State {
    /// The pointer draws it.
    Drawing,
    /// A drag from `Palette` is over the canvas: the corner is under the pointer.
    Dragged,
    /// Asked of the host, since then on the clock of egui: the preview stays until the new drawing.
    Asked { since: f64 },
}

/// Two corners on the grid, in hundredths of the drawing.
type Corners = ((i64, i64), (i64, i64));

/// A structure being drawn.
pub(crate) struct Framing {
    new: NewStructure,
    state: State,
    /// Where it was chosen, in units: its corner when Enter places it with the pointer off the canvas.
    chosen: Pos2,
    first: Option<Corner>,
    /// The second corner, in units: where the pointer is.
    to: Pos2,
    /// The drag under way put the first corner.
    from_press: bool,
    /// The canvas had the keyboard since it was chosen.
    held: bool,
    /// What the two corners give, and the corners it was worked out for: the walk of the reads is not made twice.
    seen: Option<(Corners, Option<Surrounding>)>,
}

impl Framing {
    fn new(new: NewStructure, state: State, chosen: Pos2) -> Framing {
        Framing { new, state, chosen, first: None, to: chosen, from_press: false, held: false, seen: None }
    }

    /// Whether the pointer and the keys are its own.
    fn draws(&self) -> bool {
        self.state == State::Drawing
    }

    /// What the two corners give, on `drawing`: worked out again only when one of them changed place on the grid.
    fn surrounding(&mut self, drawing: &Drawing) -> Option<&Surrounding> {
        let first = self.first.as_ref()?;
        // On the grid of 8 of the frame, as `surrounding` reads them, so that a pointer that moves within a step asks nothing.
        let origin = drawing.bodies.get(first.body)?.origin;
        let snapped = |unit: Pos2| {
            let (x, y) = wiring::hundredths(unit);
            (crate::rerouting::snap(x, origin.0), crate::rerouting::snap(y, origin.1))
        };
        let corners = (snapped(first.unit), snapped(self.to));
        if self.seen.as_ref().is_none_or(|(known, _)| *known != corners) {
            self.seen = Some((corners, labcraft_diagram::surrounding(drawing, &self.new.head, first.body, corners.0, corners.1)));
        }
        self.seen.as_ref()?.1.as_ref()
    }

    /// The same on another drawing: its corner in the same frame, found again by its name; a corner whose frame went is
    /// taken back. `shift`: how far the drawing moved, in units.
    fn again(mut self, old: &Drawing, new: &Drawing, shift: Vec2) -> Framing {
        self.seen = None;
        self.chosen += shift;
        self.first = self.first.take().and_then(|corner| {
            let body = (0..new.bodies.len()).find(|&body| in_frame_of(new, body).as_ref() == Some(&corner.within))?;
            let origin = |drawing: &Drawing, body: usize| drawing.bodies.get(body).map(|found| wiring::unit(found.origin));
            let moved = origin(new, body)? - origin(old, corner.body)?;
            self.to += moved;
            Some(Corner { unit: corner.unit + moved, body, ..corner })
        });
        self
    }
}

impl Canvas {
    /// Takes `new` as the tool of the pointer, for one structure (notation 2.7). `screen`: where it was chosen, its corner
    /// when Enter places it with the pointer off the canvas; else the middle of the view. Nothing without a drawing.
    pub fn draw_structure(&mut self, new: NewStructure, screen: Option<Pos2>) {
        if self.drawing.is_none() {
            return;
        }
        let chosen = self.unit_at(screen.unwrap_or_else(|| self.rect.center()));
        self.wiring = None;
        self.naming = None;
        self.framing = Some(Framing::new(new, State::Drawing, chosen));
        // Escape and Enter are its own.
        self.refocus = true;
    }

    /// Whether a structure is being drawn.
    pub fn draws_structure(&self) -> bool {
        self.framing.as_ref().is_some_and(Framing::draws)
    }

    /// The structure held: drawn by its corners, or dragged from `Palette`.
    pub fn structure_held(&self) -> Option<&NewStructure> {
        self.framing.as_ref().map(|framing| &framing.new)
    }

    /// The structure held becomes `new`, its corners kept: the same one under the names that another drawing leaves (N-14).
    pub fn hold_again(&mut self, new: NewStructure) {
        if let Some(framing) = &mut self.framing {
            framing.new = new;
            framing.seen = None;
        }
    }

    /// Whether a structure being drawn has its first corner: a gesture under way (architecture 12.5).
    pub(crate) fn frames_from_a_corner(&self) -> bool {
        self.framing.as_ref().is_some_and(|framing| framing.draws() && framing.first.is_some())
    }

    /// The structure asked for failed, or is drawn: its preview goes.
    pub(crate) fn end_framing_asked(&mut self) {
        self.framing = self.framing.take().filter(|framing| !matches!(framing.state, State::Asked { .. }));
    }

    /// On another drawing: what was asked for is in it; what is being drawn goes on.
    pub(crate) fn framing_again(&mut self, new: &Drawing, shift: Vec2) {
        self.end_framing_asked();
        self.framing = match (self.framing.take(), &self.drawing) {
            (Some(framing), Some(old)) => Some(framing.again(old, new, shift)),
            _ => None,
        };
    }

    /// The input of a frame while a structure is drawn: whether the pointer and the keys are its own.
    pub(crate) fn frame_structure(&mut self, ui: &Ui, response: &Response, frame: &Frame, input: &mut Input) -> bool {
        let ctx = &frame.ctx;
        self.structure_dragged(response, frame, input);
        if let Some(State::Asked { since }) = self.framing.as_ref().map(|framing| framing.state) {
            if frame.now - since > wiring::ASKED_SECONDS {
                self.framing = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(wiring::ASKED_SECONDS));
            }
        }
        if !self.draws_structure() {
            return false;
        }
        if response.clicked() || response.drag_started() {
            response.request_focus();
        }
        // Another field took the keyboard: the tool is given up, as Escape gives it up, which it would not hear there.
        let elsewhere = ctx.memory(|memory| memory.focused()).map(|focused| focused != response.id);
        // Behind a dialog, the tool stays held, and the canvas leaves the dialog the keyboard and its keys (ide.md 2).
        let front = in_front(ctx, response.layer_id);
        match (&mut self.framing, elsewhere) {
            (Some(framing), Some(true)) if framing.held => {
                self.framing = None;
                return false;
            }
            (Some(framing), Some(false)) => framing.held = true,
            (_, None) if front => response.request_focus(),
            _ => {}
        }
        let hears = front && response.has_focus();
        if hears {
            ui.memory_mut(|memory| {
                let arrows = egui::EventFilter { tab: false, horizontal_arrows: true, vertical_arrows: true, escape: true };
                memory.set_focus_lock_filter(response.id, arrows);
            });
            if ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.framing = None;
                return true;
            }
        }
        let over = ctx.pointer_latest_pos().filter(|at| frame.rect.contains(*at)).map(|at| self.unit_at(at));
        if let (Some(framing), Some(at)) = (&mut self.framing, over)
            && framing.to != at
        {
            framing.to = at;
            ctx.request_repaint();
        }
        // Enter: the default size, its corner at the first one put, else at the pointer.
        if hears && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Enter)) {
            let chosen = self.framing.as_ref().map(|framing| framing.first.as_ref().map_or(framing.chosen, |first| first.unit));
            let corner = match (self.frames_from_a_corner(), over) {
                (false, Some(at)) => Some(at),
                _ => chosen,
            };
            if let Some(corner) = corner {
                self.place_default(frame, corner, input);
            }
            return true;
        }
        let distance = |canvas: &Canvas, a: Pos2, b: Pos2| a.distance(b) * canvas.viewport.zoom;
        if response.drag_started_by(PointerButton::Primary)
            && let Some(from) = ctx.input(|input| input.pointer.press_origin()).map(|at| self.unit_at(at))
        {
            let put = !self.frames_from_a_corner();
            if put {
                self.put_corner(frame, from);
            }
            if let Some(framing) = &mut self.framing {
                framing.from_press = put;
            }
        }
        let at = response.interact_pointer_pos().map(|at| self.unit_at(at));
        let first = self.framing.as_ref().and_then(|framing| framing.first.as_ref()).map(|first| first.unit);
        if response.clicked_by(PointerButton::Primary)
            && let Some(at) = at
        {
            match first {
                None => self.put_corner(frame, at),
                Some(first) if response.double_clicked() && distance(self, first, at) <= DOUBLE_REACH => self.place_default(frame, first, input),
                Some(_) => self.place(frame, at, input),
            }
        } else if response.drag_stopped_by(PointerButton::Primary)
            && let (Some(at), Some(first)) = (at, first)
        {
            // A press held without moving is a click: it put the first corner, or puts the second.
            let from_press = self.framing.as_ref().is_some_and(|framing| framing.from_press);
            if !(from_press && distance(self, first, at) < CLICK_REACH) {
                self.place(frame, at, input);
            }
        }
        true
    }

    /// The first corner at `unit`: the structure goes in the frame under it.
    fn put_corner(&mut self, frame: &Frame, unit: Pos2) {
        let (within, _, body) = self.frame_body(&frame.drawing, &|within| frame.visible(within), unit);
        if let Some(framing) = &mut self.framing {
            framing.first = Some(Corner { unit, within, body });
            framing.to = unit;
            frame.ctx.request_repaint();
        }
    }

    /// The default size from `corner`.
    fn place_default(&mut self, frame: &Frame, corner: Pos2, input: &mut Input) {
        self.put_corner(frame, corner);
        self.place(frame, corner + DEFAULT_SIZE, input);
    }

    /// The second corner at `to`: the host is asked for the structure.
    fn place(&mut self, frame: &Frame, to: Pos2, input: &mut Input) {
        let drawing = &frame.drawing;
        let Some(framing) = &mut self.framing else { return };
        framing.to = to;
        let (Some(seen), Some(first)) = (framing.surrounding(drawing).cloned(), framing.first.clone()) else {
            self.framing = None;
            return;
        };
        let nodes = names_of(drawing, &seen.nodes);
        if nodes.len() != seen.nodes.len() {
            input.intents.push(Intent::Say(says!("A node there has no name that a command takes: give it a label")));
            self.framing = None;
            return;
        }
        framing.state = State::Asked { since: frame.now };
        input.intents.push(Intent::Structure { new: framing.new.clone(), nodes, within: first.within, at: seen.at(), size: seen.size() });
    }

    /// A structure dragged from `Palette` over the canvas, its payload the [`StructureKind`]: its preview at the default size,
    /// its corner at the pointer, and the structure where it is released.
    fn structure_dragged(&mut self, response: &Response, frame: &Frame, input: &mut Input) {
        // Any drag onto the canvas gives the tool up.
        if egui::DragAndDrop::has_any_payload(&frame.ctx) && self.draws_structure() {
            self.framing = None;
        }
        let dragged = egui::DragAndDrop::payload::<StructureKind>(&frame.ctx);
        let over = frame.ctx.pointer_latest_pos().filter(|at| frame.rect.contains(*at)).map(|at| self.unit_at(at));
        let (Some(dragged), Some(corner)) = (dragged, over) else {
            self.framing = self.framing.take().filter(|framing| framing.state != State::Dragged);
            return;
        };
        if !self.framing.as_ref().is_some_and(|framing| framing.state == State::Dragged) {
            let new = NewStructure::of_a_hole(*dragged, &names_taken(&frame.drawing));
            self.framing = Some(Framing::new(new, State::Dragged, corner));
        }
        if response.dnd_release_payload::<StructureKind>().is_some() {
            self.place_default(frame, corner, input);
            return;
        }
        if let Some(framing) = &mut self.framing
            && framing.first.as_ref().is_none_or(|first| first.unit != corner)
        {
            self.put_corner(frame, corner);
            if let Some(framing) = &mut self.framing {
                framing.to = corner + DEFAULT_SIZE;
            }
        }
    }

    /// What the status bar says while a structure is drawn: what the next click does, and how many nodes it takes.
    pub(crate) fn framing_said(&mut self) -> Option<String> {
        let drawing = self.drawing.clone()?;
        let framing = self.framing.as_mut().filter(|framing| framing.draws())?;
        let word = framing.new.head.kind.keyword();
        if framing.first.is_none() {
            return Some(tf!("{word}: click the first corner · double-click or Enter: default size · Esc", word));
        }
        Some(match framing.surrounding(&drawing).map_or(0, |seen| seen.nodes.len()) {
            0 => tf!("{word}: click the second corner · Esc", word),
            count => {
                tn!(count, "{word} around {n} node: click the second corner · Esc", "{word} around {n} nodes: click the second corner · Esc", word)
            }
        })
    }

    /// The cross with the mark of the structure before its first corner; then its frame, dashed in `select.stroke`, with its
    /// band and its tabs, and the nodes it takes, lit.
    pub(crate) fn paint_framing(&mut self, painter: &egui::Painter, frame: &Frame, theme: Theme, scale: &Scale, to_screen: &dyn Fn(Vec2) -> Pos2) {
        let Some(framing) = &mut self.framing else { return };
        let (ctx, drawing, zoom) = (&frame.ctx, &frame.drawing, self.viewport.zoom);
        if framing.draws() && frame.at.is_some() {
            ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            if framing.first.is_none()
                && let Some(at) = frame.at
            {
                paint_structure_mark(painter, theme, framing.new.head.kind, to_screen(at.to_vec2()) + MARK_BESIDE, MARK_SIDE, 1.0);
            }
        }
        framing.surrounding(drawing);
        let (Some((_, Some(seen))), Some(first)) = (&framing.seen, &framing.first) else { return };
        let shapes = labcraft_diagram::previewed(drawing, &framing.new.head, first.body, seen.area);
        Painted::of(ctx, drawing, &shapes, theme, &Scale::plain(zoom)).paint(painter, to_screen(Vec2::ZERO), 1.0, zoom, true);
        let select = theme.color("select.stroke");
        let (x, y, width, height) = seen.area;
        let area = Rect::from_min_max(to_screen(wiring::unit((x, y)).to_vec2()), to_screen(wiring::unit((x + width, y + height)).to_vec2()));
        let corners = [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom(), area.left_top()];
        painter.extend(egui::Shape::dashed_line(&corners, egui::Stroke::new(2.0, select), 6.0, 4.0));
        for &placed in &seen.nodes {
            let lit = self.painter.made(ctx, drawing, Over::SelectedNode(placed), theme, scale, || labcraft_diagram::selected_node(drawing, placed));
            lit.paint(painter, to_screen(Vec2::ZERO), zoom / scale.step, zoom, true);
        }
    }
}

/// The mark of a kind of structure (notation 5), centred on `centre`, in a square of `side` points: beside the cross of the
/// tool, on the buttons of the list and on the tiles of `Palette`. `opacity`: less than 1 for one that cannot be chosen.
pub fn paint_structure_mark(painter: &egui::Painter, theme: Theme, kind: StructureKind, centre: Pos2, side: f32, opacity: f32) {
    let point = |&(x, y): &(i64, i64)| centre + Vec2::new(x as f32, y as f32) / 100.0;
    for shape in labcraft_diagram::structure_mark(kind, (side * 100.0) as i64) {
        let labcraft_diagram::Shape::Poly { points, closed, paint } = shape else { continue };
        let points: Vec<Pos2> = points.iter().map(point).collect();
        if let Some(fill) = paint.fill {
            painter.add(egui::Shape::convex_polygon(points, theme.colour(fill).gamma_multiply(opacity), egui::Stroke::NONE));
            continue;
        }
        let Some(stroke) = paint.stroke else { continue };
        let width = (side / (style::frame_mark() as f32 / 100.0) * 1.5).clamp(1.2, 2.5);
        let stroke = egui::Stroke::new(width, theme.colour(stroke).gamma_multiply(opacity));
        painter.add(if closed { egui::Shape::closed_line(points, stroke) } else { egui::Shape::line(points, stroke) });
    }
}
