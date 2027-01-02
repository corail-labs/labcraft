//! What a click takes at a point, and how the canvas lights it before the click (notation 2.5, "What a click would take
//! lights up"). [`Canvas::click_takes`] is the one place that says it: the click acts on its answer and the hover draws
//! it, so that the two never disagree.

use std::collections::BTreeSet;

use egui::{Pos2, Rect, Vec2};
use labcraft_diagram::{Detail, Drawing, ElementPlace, TabKind, style};

use crate::pixels::Scale;
use crate::select::{Hit, Index};
use crate::{Canvas, Frame, Theme, arrays, fields, lifting, open, paths, select, signature, wiring};

/// What a click takes at a point.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Clicked {
    /// What works before the selection: a tab, the `+` after the tabs, the selector of an iteration.
    Control,
    /// The scroll bar of an enlarged array: its lines move, and nothing is selected.
    Track,
    /// The `+` under an enlarged array, by its index in [`Drawing::placed`]: the field of a new element opens.
    Plus(usize),
    /// The pill of a field, as [`paths::pill_under`] gives it: the list of the fields opens.
    FieldPill((usize, usize)),
    /// The box of a constant written on a terminal, or of the default of an input of the function: that terminal, by its index in [`Drawing::ports`], and the box in units.
    Constant(usize, Rect),
    /// An open wire, and whether by its end.
    Open(open::Open, bool),
    /// A terminal, by its index in [`Drawing::ports`].
    Terminal(usize),
    /// The name of a terminal of the function, by that terminal: as the terminal for a click, and its square for a drag.
    Name(usize),
    /// A notch, likewise.
    Notch(usize),
    /// A square on the edge of a structure or of the function, by the terminal that stands for it ([`wiring::square_at`]).
    Square(usize),
    /// What the selection of the host holds; for a wire, the readers of the one branch that the click is on (notation 2.5).
    Selects(Hit, Option<BTreeSet<usize>>),
}

impl Clicked {
    /// Whether the click selects it: what does something else is not lit.
    pub(crate) fn selects(&self) -> bool {
        !matches!(self, Clicked::Control | Clicked::Track | Clicked::Plus(_) | Clicked::FieldPill(_))
    }

    /// The wire it is, by its group, and the readers of the one branch taken.
    pub(crate) fn wire(&self) -> Option<(usize, Option<&BTreeSet<usize>>)> {
        match self {
            Clicked::Selects(Hit::Wire(group), branch) => Some((*group, branch.as_ref())),
            Clicked::Open(open, _) => Some((open.group, None)),
            _ => None,
        }
    }

    /// The square of the input or the output of the function that it is, by its terminal (notation 2); none on that terminal itself, where a
    /// wire starts.
    fn square_of_the_function(&self, drawing: &Drawing) -> Option<usize> {
        let port = match self {
            Clicked::Name(port) => *port,
            Clicked::Selects(Hit::Terminal(hint), _) => select::port_of(drawing, *hint)?,
            _ => return None,
        };
        signature::square_of(drawing.ports.get(port)?).map(|_| port)
    }

    /// The centre of the terminal it is, in units.
    fn terminal(&self, drawing: &Drawing) -> Option<Pos2> {
        match self {
            Clicked::Terminal(port) | Clicked::Name(port) | Clicked::Notch(port) => drawing.ports.get(*port).map(wiring::centre),
            Clicked::Selects(Hit::Terminal(hint), _) => drawing.hints.get(*hint).map(|hint| select::hint_rect(hint).center()),
            _ => None,
        }
    }
}

/// The least radius of the ring of a terminal and the least width of a line lit, in points of the screen.
const LEAST_RING: f32 = 5.0;
const LEAST_LINE: f32 = 1.5;
/// The radius of that ring, as that of a terminal selected, and the width of the line along a wire, in units.
const RING: f32 = 6.0;
/// How far the outline of a square is from it, in units: past its line, between the centres of its terminals.
const AROUND: f32 = 2.0;
const WIRE: f32 = 3.0;

impl Canvas {
    /// What a click at `at`, in units, takes, in the order of the click (notation 2.6); `adding`, with Shift or Ctrl held, which
    /// add to the selection only what it holds. None on the empty canvas.
    pub(crate) fn click_takes(&self, frame: &Frame, at: Pos2, adding: bool) -> Option<Clicked> {
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let visible = |within: Option<usize>| frame.visible(within);
        if self.on_a_control(frame, at) {
            return Some(Clicked::Control);
        }
        // While nodes glide, what is on them is drawn away from its place.
        if frame.offsets.is_none() {
            let shown = |placed: usize| self.grid.shown(placed, &visible);
            let coarse = zoom < style::factor(style::coarse_zoom());
            if !coarse && arrays::on_track(drawing, at, &shown).is_some() {
                return Some(Clicked::Track);
            }
            if !adding && let Some(taken) = self.on_a_node(frame, at) {
                return Some(taken);
            }
        }
        self.selects_at(frame, at).map(|(hit, branch)| Clicked::Selects(hit, branch))
    }

    /// What the selection of the host takes at `at`, in units, and for a wire the readers of the one branch there.
    pub(crate) fn selects_at(&self, frame: &Frame, at: Pos2) -> Option<(Hit, Option<BTreeSet<usize>>)> {
        let hit = self.hit_at(frame, at)?;
        let branch =
            if let Hit::Wire(group) = hit { crate::branch_at(&frame.drawing, group, at, crate::wire_reach(self.viewport.zoom)) } else { None };
        Some((hit, branch))
    }

    /// The wire at `at`, in units, that a click with Alt starts a branch of, and that branch (notation 2.7);
    /// none on a tab, a square or another control, which goes first.
    pub(crate) fn branch_from(&self, frame: &Frame, at: Pos2) -> Option<(Clicked, wiring::Wiring)> {
        if self.on_a_control(frame, at) || wiring::square_at(&frame.drawing, at, &|within| frame.visible(within)).is_some() {
            return None;
        }
        let (hit, readers) = self.selects_at(frame, at)?;
        let Hit::Wire(group) = hit else { return None };
        let branch = wiring::Wiring::branch(&frame.drawing, group, at, (5.0 / self.viewport.zoom).max(crate::BRANCH_REACH))?;
        Some((Clicked::Selects(hit, readers), branch))
    }

    /// The node, the wire or the terminal of the function under `at`, in units.
    pub(crate) fn hit_at(&self, frame: &Frame, at: Pos2) -> Option<Hit> {
        let visible = |within: Option<usize>| frame.visible(within);
        select::hit(&frame.drawing, &self.index, &frame.groups, at, crate::wire_reach(self.viewport.zoom), &visible)
    }

    /// Whether `at`, in units, is in the box of a node drawn as a plain rectangle, below `zoom.coarse` (notation 7): all
    /// of it takes the node (2.6).
    pub(crate) fn on_a_plain_rectangle(&self, frame: &Frame, at: Pos2) -> bool {
        !Detail::Label.shown_at(self.viewport.zoom) && crate::in_a_node(&frame.drawing, &self.index, at, &|within| frame.visible(within))
    }

    /// What the selection of the host does not hold: the parts of a node, its terminals, the open wires.
    fn on_a_node(&self, frame: &Frame, at: Pos2) -> Option<Clicked> {
        if self.on_a_plain_rectangle(frame, at) {
            return None;
        }
        let (drawing, zoom) = (&frame.drawing, self.viewport.zoom);
        let visible = |within: Option<usize>| frame.visible(within);
        let shown = |placed: usize| self.grid.shown(placed, &visible);
        // Not over what the canvas draws there: a node, a wire, a terminal under the `+` takes the click.
        if let Some((placed, _)) =
            lifting::plus_under(drawing, at, &shown).filter(|(placed, _)| self.hit_at(frame, at).is_none_or(|hit| hit == Hit::Node(*placed)))
        {
            return Some(Clicked::Plus(placed));
        }
        if let Some((port, area)) = fields::constant_under(drawing, at, &visible) {
            return Some(Clicked::Constant(port, area));
        }
        if let Some((port, area)) = signature::default_under(drawing, at) {
            return Some(Clicked::Constant(port, area));
        }
        if let Some(pill) = paths::pill_under(drawing, at, &visible) {
            return Some(Clicked::FieldPill(pill));
        }
        if let Some(square) = wiring::square_at(drawing, at, &visible) {
            return Some(Clicked::Square(square));
        }
        if let Some((port, by_name)) = crate::terminal_pressed(drawing, &self.index, at, zoom, &visible) {
            return Some(if by_name { Clicked::Name(port) } else { Clicked::Terminal(port) });
        }
        if let Some((found, end)) = self.open_under(frame, at) {
            return Some(Clicked::Open(found, end));
        }
        self.notch_under(frame, at).map(|(_, notch)| Clicked::Notch(notch))
    }

    /// What is lit: what the menu open acts on, else `taken`, what a click would take where the pointer is with `held` down,
    /// when it selects something, with no button pressed and no gesture under way (notation 2.5).
    pub(crate) fn lit(&self, frame: &Frame, held: egui::Modifiers, taken: Option<&Clicked>) -> Option<Clicked> {
        if frame.offsets.is_some() || self.busy() || self.draws_structure() {
            return None;
        }
        if let Some(menu) = &self.menu {
            return menu.lit.clone();
        }
        let taken = taken.filter(|taken| taken.selects())?;
        if frame.ctx.input(|input| input.pointer.any_down()) {
            return None;
        }
        Some(match taken {
            // The branch selected alone already: the click takes the whole value.
            Clicked::Selects(Hit::Wire(group), Some(readers)) if !held.shift && !held.command && self.selected_alone(*group, readers) => {
                Clicked::Selects(Hit::Wire(*group), None)
            }
            _ => taken.clone(),
        })
    }

    /// Whether `at`, in units, is on a tab, on the `+` after the tabs or on the selector of an iteration.
    fn on_a_control(&self, frame: &Frame, at: Pos2) -> bool {
        let visible = |within: Option<usize>| frame.visible(within);
        let tab_shown = |tab: &labcraft_diagram::Tab| frame.tab_shown(tab);
        let coarse = self.viewport.zoom < style::factor(style::coarse_zoom());
        frame.drawing.tabs.iter().any(|tab| frame.tab_shown(tab) && frame.tab_area(tab).contains(at))
            || crate::parts::plus_tabs(&frame.drawing, &|placed| frame.offset_of(Some(placed)), &tab_shown).iter().any(|(_, area)| area.contains(at))
            || (!coarse && frame.values.is_some() && self.values.as_ref().is_some_and(|values| values.selector_at(at, &visible).is_some()))
    }
}

/// The lines of the wire lit, in hundredths, and what they are of: the drawing, the group, the branch.
#[derive(Clone, Debug)]
pub(crate) struct Lines {
    of: (u64, usize, Option<BTreeSet<usize>>),
    lines: Vec<Vec<(i64, i64)>>,
}

impl Lines {
    /// Those of `group`, or of its branch to `branch` alone, worked out when `kept` is of something else: the pointer rests on
    /// one wire for many frames, and a value may have a thousand readers.
    pub(crate) fn kept<'k>(
        kept: &'k mut Option<Lines>,
        drawing: &Drawing,
        generation: u64,
        group: usize,
        branch: Option<&BTreeSet<usize>>,
    ) -> &'k [Vec<(i64, i64)>] {
        let same = |found: &Lines| found.of.0 == generation && found.of.1 == group && found.of.2.as_ref() == branch;
        if !kept.as_ref().is_some_and(same) {
            *kept = None;
        }
        let made = || Lines { of: (generation, group, branch.cloned()), lines: labcraft_diagram::wire_lines(drawing, group, branch) };
        &kept.get_or_insert_with(made).lines
    }
}

/// Paints a wire lit, a line in `select.stroke` along it: a selection is a halo, wider and pale, so that both show at once.
pub(crate) fn paint_wire(
    painter: &egui::Painter,
    lines: &[Vec<(i64, i64)>],
    theme: Theme,
    zoom: f32,
    to_screen: &dyn Fn(Vec2) -> Pos2,
    scale: &Scale,
) {
    let stroke = egui::Stroke::new((WIRE * zoom).max(LEAST_LINE), theme.color("select.stroke"));
    // A value may have a thousand readers, most of them out of view.
    let seen = painter.clip_rect().expand(stroke.width);
    for line in lines {
        let points: Vec<Pos2> = line.iter().map(|&point| to_screen(wiring::unit(scale.on_its_wire(point)).to_vec2())).collect();
        if Rect::from_points(&points).intersects(seen) {
            painter.add(egui::Shape::line(points, stroke));
        }
    }
}

/// The outline around the square that the terminal `port` stands for, lit or selected, in units: its area and its corners.
pub(crate) fn around_a_square(drawing: &Drawing, port: usize) -> Option<(Rect, f32)> {
    let area = fields::units(drawing.ports.get(port)?.square?);
    Some((area.expand(AROUND), style::radius() as f32 / 100.0))
}

/// The line of what is lit, thinner than that of a selection.
fn thin_line(theme: Theme, zoom: f32) -> egui::Stroke {
    egui::Stroke::new((style::mark_width() as f32 / 200.0 * zoom).max(LEAST_LINE), theme.color("select.stroke"))
}

/// Paints the outline of an area lit, in units: the box of a constant, a tag, an arm.
fn paint_area(painter: &egui::Painter, area: Rect, theme: Theme, zoom: f32, to_screen: &dyn Fn(Vec2) -> Pos2) {
    let area = Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2()));
    painter.rect_stroke(area, style::radius() as f32 / 100.0 * zoom, thin_line(theme, zoom), egui::StrokeKind::Outside);
}

/// What names the elements selected on the panel beside the diagram, which lights with them (notation 3.1).
#[derive(Clone, Debug, Default)]
pub(crate) struct OfElements {
    /// The drawing and the elements that `places` are of.
    of: Option<(u64, Vec<String>)>,
    places: Vec<ElementPlace>,
}

impl OfElements {
    /// Finds the places of `elements` on `drawing`, the one of `generation`, unless they were found there already.
    pub(crate) fn follow(&mut self, drawing: &Drawing, generation: u64, elements: &[String]) {
        if self.of.as_ref().is_some_and(|(at, of)| *at == generation && of == elements) {
            return;
        }
        self.places = drawing.places_of_elements(elements);
        self.of = Some((generation, elements.to_vec()));
    }

    /// Lights those that show, as what a click would take: a tag by its box, or by its node where the zoom leaves none; an arm by its
    /// tab, or by its frame where it has none.
    pub(crate) fn paint(&self, painter: &egui::Painter, frame: &Frame, index: &Index, theme: Theme, zoom: f32, to_screen: &dyn Fn(Vec2) -> Pos2) {
        let drawing = &*frame.drawing;
        let visible = |within: Option<usize>| frame.visible(within);
        let coarse = zoom < style::factor(style::coarse_zoom());
        let light = |taken: Clicked| paint(painter, drawing, &taken, theme, zoom, to_screen);
        let node = |placed: usize| {
            if index.node_shown(placed, &visible) {
                light(Clicked::Selects(Hit::Node(placed), None));
            }
        };
        for place in &self.places {
            match *place {
                ElementPlace::Terminal(hint) => light(Clicked::Selects(Hit::Terminal(hint), None)),
                ElementPlace::Node(placed) => node(placed),
                ElementPlace::Argument(at) => {
                    let Some(port) = drawing.ports.get(at).filter(|port| visible(port.within)) else { continue };
                    match (port.placed, port.tag) {
                        (Some(placed), _) if coarse => node(placed),
                        (_, Some(tag)) => paint_area(painter, fields::units(tag), theme, zoom, to_screen),
                        _ => light(Clicked::Terminal(at)),
                    }
                }
                ElementPlace::Arm(body) => {
                    if let Some(area) = arm_area(frame, index, body) {
                        paint_area(painter, area, theme, zoom, to_screen);
                    }
                }
            }
        }
    }
}

/// Where the arm `body` shows, in units: its tab, or its title in a selector; its frame where its structure has no tabs.
fn arm_area(frame: &Frame, index: &Index, body: usize) -> Option<Rect> {
    let (_, tabbed) = index.owner_of(body)?;
    if let Some(arm) = tabbed {
        let tab = frame.drawing.tabs.iter().find(|tab| tab.arm == arm && tab.kind != TabKind::Step && frame.tab_shown(tab))?;
        return Some(frame.tab_area(tab));
    }
    select::body_rect(&frame.drawing, body).filter(|_| index.body_shown(body, &|within| frame.visible(within)))
}

/// Paints what is lit but a wire ([`paint_wire`]), in `select.stroke`, thinner than a selection (notation 2.5): an outline
/// around a node, a square or the box of a constant, a ring around a terminal. The line and the ring keep a least size on the screen.
pub(crate) fn paint(painter: &egui::Painter, drawing: &Drawing, taken: &Clicked, theme: Theme, zoom: f32, to_screen: &dyn Fn(Vec2) -> Pos2) {
    let thin = thin_line(theme, zoom);
    let screen = |area: Rect| Rect::from_min_max(to_screen(area.min.to_vec2()), to_screen(area.max.to_vec2()));
    let around = |port: usize| {
        if let Some((area, radius)) = around_a_square(drawing, port) {
            painter.rect_stroke(screen(area), radius * zoom, thin, egui::StrokeKind::Middle);
        }
    };
    if let Some(port) = taken.square_of_the_function(drawing) {
        around(port);
        return;
    }
    if let Some(centre) = taken.terminal(drawing) {
        painter.circle_stroke(to_screen(centre.to_vec2()), (RING * zoom).max(LEAST_RING), thin);
        return;
    }
    match taken {
        Clicked::Constant(_, area) => paint_area(painter, *area, theme, zoom, to_screen),
        Clicked::Square(port) => around(*port),
        Clicked::Selects(Hit::Node(placed), _) => {
            // On the outline of a selection, corners included: the two are one when both show.
            for shape in labcraft_diagram::selected_node(drawing, *placed) {
                let labcraft_diagram::Shape::Rect { radius, .. } = shape else { continue };
                painter.rect_stroke(screen(crate::extent(&shape)), radius as f32 / 100.0 * zoom, thin, egui::StrokeKind::Middle);
            }
        }
        _ => {}
    }
}

/// The text of a hint of the drawing, in the language shown. Its first line is the name and the type of a terminal, which stay as they
/// are, but for a sentence, which starts with a name between backticks.
pub(crate) fn hint_says(text: &str) -> String {
    match text.split_once('\n') {
        _ if text.starts_with('`') => kit_i18n::message(text),
        Some((name, notes)) => format!("{name}\n{}", kit_i18n::message(notes)),
        None => text.to_owned(),
    }
}

/// What the tooltip of the terminal lit says, or of the one whose constant is: its name, its exact type, the default of an
/// input that no argument wires (notation 3.2, 4.1). None for anything else.
pub(crate) fn terminal_hint(drawing: &Drawing, taken: &Clicked, visible: &dyn Fn(Option<usize>) -> bool) -> Option<String> {
    let port = match taken {
        Clicked::Selects(Hit::Terminal(hint), _) => return drawing.hints.get(*hint).map(|hint| hint_says(&hint.text)),
        Clicked::Square(port) if !signature::of_the_function(drawing.ports.get(*port)?) => return crate::parts::square_says(drawing, *port),
        Clicked::Terminal(port) | Clicked::Name(port) | Clicked::Notch(port) | Clicked::Square(port) | Clicked::Constant(port, _) => {
            drawing.ports.get(*port)?
        }
        Clicked::Open(open, true) => {
            return hints_at(drawing, open::end_on_canvas(drawing, open), visible).next_back().map(|hint| hint_says(&hint.text));
        }
        _ => return None,
    };
    // The areas of the two terminals of a square meet at the edge: the one of this name first.
    let of_its_name = |hint: &&labcraft_diagram::Hint| {
        !port.caption.is_empty() && hint.text.strip_prefix(&port.caption).is_some_and(|rest| rest.starts_with([':', ' ']))
    };
    let at = wiring::centre(port);
    hints_at(drawing, at, visible).rfind(of_its_name).or_else(|| hints_at(drawing, at, visible).next_back()).map(|hint| hint_says(&hint.text))
}

/// The tooltips of the terminals shown at `at`, in units, in the order of the drawing: the arms in tabs share their place.
fn hints_at<'d>(
    drawing: &'d Drawing,
    at: Pos2,
    visible: &dyn Fn(Option<usize>) -> bool,
) -> impl DoubleEndedIterator<Item = &'d labcraft_diagram::Hint> {
    drawing.hints.iter().filter(move |hint| visible(hint.within) && select::hint_rect(hint).center().distance(at) < 1.0)
}

/// Shows the tooltip of a terminal beside the pointer, without the delay of egui (notation 2.5); not while a button is down,
/// nor after a click or a turn of the wheel until the pointer moves, as egui does for the others.
pub(crate) fn tell_at_once(response: &egui::Response, text: String) {
    let ctx = &response.ctx;
    let delay = ctx.global_style().interaction.tooltip_delay;
    let quiet = ctx.input(|input| {
        let pointer = &input.pointer;
        pointer.any_down() || pointer.time_since_last_click() < pointer.time_since_last_movement() + 0.1 || input.time_since_last_scroll() < delay
    });
    if quiet || !response.hovered() {
        return;
    }
    // An id of its own: under that of the canvas, egui would show the next tooltip of the canvas at once too.
    egui::Tooltip::always_open(ctx.clone(), response.layer_id, response.id.with("terminal"), egui::PopupAnchor::Pointer).gap(12.0).show(|ui| {
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.label(text);
    });
}
