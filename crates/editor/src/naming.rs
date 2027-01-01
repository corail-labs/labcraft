//! The list of the elements that an input can name (notation 2.6, #525): the argument of an element parameter, or the
//! element of a `ui.get` or a `ui.set`. The elements that fit come first; the others are greyed, with their type, so the
//! list says why they are not offered. A choice is `input.set_element`, and so is the drop of an element dragged there
//! from the view `Panel` (#575).

use egui::{DragAndDrop, Pos2, Rect, Response, RichText, Vec2};
use kit_i18n::{tf, tl};
use labcraft_diagram::{DraggedElement, Drawing, ElementInput, Holds, Placed};

use crate::select::node_rect;
use crate::sources::{clicked_elsewhere, take_key};
use crate::wiring::{centre, reason_at};
use crate::{Canvas, Frame, Input, Intent, Shown, ghost, paint_note, reach_on_a_node};

/// How near its terminal the pointer finds an input, in units.
pub(crate) const REACH: f32 = 6.0;

/// The id of the area of the list.
const AREA: &str = "labcraft-element-list";

/// The input that names an element under `unit`, by its index in [`Drawing::element_inputs`]: the terminal of an element
/// parameter, or its tag (or its hole) left of it, level with it; a `ui.get` or a `ui.set` anywhere on its face, or
/// on the name of its element under it.
/// `offset_of` moves a node where it glides.
pub(crate) fn input_at(
    drawing: &Drawing,
    unit: Pos2,
    reach: Option<f32>,
    offset_of: &dyn Fn(usize) -> Vec2,
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<usize> {
    let found = drawing.element_inputs.iter().position(|input| {
        let offset = offset_of(input.placed);
        let Some(port) = input.port.and_then(|port| drawing.ports.get(port)) else {
            return face_of(drawing, input.placed, visible).is_some_and(|face| face.translate(offset).contains(unit));
        };
        if !visible(port.within) {
            return false;
        }
        let point = centre(port) + offset;
        // No reach on a plain rectangle, which draws neither the box nor the tag below.
        let Some(reach) = reach else { return false };
        if point.distance(unit) <= reach {
            return true;
        }
        // A constant there by mistake, or a hole; the tag.
        [port.constant, port.tag].into_iter().flatten().any(|area| crate::fields::units(area).translate(offset).expand(2.0).contains(unit))
    });
    // The name under a node of `ui`, where it is drawn and lies over no other node.
    found.or_else(|| {
        let on_a_node = |(placed, node): (usize, &Placed)| {
            let area = node_rect(drawing, placed).map(|area| area.translate(offset_of(placed)));
            node.holds.is_empty() && area.is_some_and(|area| area.contains(unit)) && face_of(drawing, placed, visible).is_some()
        };
        let named = drawing.element_inputs.iter().position(|input| {
            let name = drawing.placed.get(input.placed).and_then(|node| node.element_box).filter(|_| input.port.is_none() && reach.is_some());
            name.is_some_and(|name| crate::fields::units(name).translate(offset_of(input.placed)).contains(unit))
                && face_of(drawing, input.placed, visible).is_some()
        });
        named.filter(|_| !drawing.placed.iter().enumerate().any(on_a_node))
    })
}

/// The face of a node, such as one of `ui`; none in an arm that is not shown, where it takes no click.
fn face_of(drawing: &Drawing, placed: usize, visible: &dyn Fn(Option<usize>) -> bool) -> Option<Rect> {
    let group = drawing.groups.iter().find(|group| group.placed == Some(placed) && group.is_node())?;
    visible(group.within).then(|| node_rect(drawing, placed)).flatten()
}

/// The input that names an element at the terminal `port`, by its index in [`Drawing::element_inputs`].
pub(crate) fn of_port(drawing: &Drawing, port: usize) -> Option<usize> {
    drawing.element_inputs.iter().position(|input| input.port == Some(port))
}

/// Whether "Remove the element" has something to clear (commands.md 9.2): an element named, or a value or a constant
/// written there by mistake; not a hole, nor an argument left out.
pub(crate) fn clearable(drawing: &Drawing, input: &ElementInput) -> bool {
    let port = input.port.and_then(|port| drawing.ports.get(port));
    !input.named.is_empty() || port.is_some_and(|port| matches!(port.holds, Holds::Wire | Holds::Constant(_)))
}

/// Whether `input` takes the element `at` of [`Drawing::nameable`].
fn fits(drawing: &Drawing, input: &ElementInput, at: usize) -> bool {
    let fitting = input.fits.and_then(|fits| drawing.element_fits.get(fits));
    fitting.is_none_or(|fitting| fitting.get(at).copied().unwrap_or(false))
}

/// Why an input does not take the element `name`.
fn refusal(name: &str) -> String {
    tf!("{name} is not of the type of this parameter", name)
}

/// One row of the list.
struct Row {
    name: String,
    /// What it is: its kind, or "element parameter", and its type.
    what: String,
    fits: bool,
}

/// The list open on an input.
pub(crate) struct Naming {
    /// By its index in [`Drawing::element_inputs`] of the drawing it opened on.
    pub input: usize,
    /// As `input.set_element` names it: the list closes when the drawing no longer has it.
    pub to: String,
    /// Where it opens, in units, without the glide of its node.
    pub at: Pos2,
    /// The node of the input, by its index in [`Drawing::placed`], whose glide moves the list.
    pub placed: usize,
    chosen: usize,
    /// The frame that opened it: its own click does not close it.
    fresh: bool,
}

/// How the list closed.
pub(crate) enum Closed {
    Open,
    Cancelled,
    /// The name chosen.
    Picked(String),
}

impl Naming {
    pub fn new(drawing: &Drawing, input: usize, at: Pos2) -> Option<Naming> {
        let found = drawing.element_inputs.get(input)?;
        let rows = rows(drawing, found);
        let chosen = rows.iter().position(|row| names(&found.named, &row.name)).or_else(|| rows.iter().position(|row| row.fits)).unwrap_or(0);
        Some(Naming { input, to: found.to.clone(), at, placed: found.placed, chosen, fresh: true })
    }

    /// The list, at `corner` on the screen, over the canvas.
    pub fn show(&mut self, ctx: &egui::Context, drawing: &Drawing, corner: Pos2) -> Closed {
        let Some(found) = drawing.element_inputs.get(self.input).filter(|found| found.to == self.to) else { return Closed::Cancelled };
        // Made again each frame: a new drawing may change what fits.
        let rows = rows(drawing, found);
        let offered: Vec<usize> = rows.iter().enumerate().filter(|(_, row)| row.fits).map(|(at, _)| at).collect();
        let key = |key: egui::Key| take_key(ctx, AREA, key);
        let (down, up, enter, escape) = (key(egui::Key::ArrowDown), key(egui::Key::ArrowUp), key(egui::Key::Enter), key(egui::Key::Escape));
        if escape {
            return Closed::Cancelled;
        }
        // The arrows go through the rows offered, the greyed ones skipped.
        let at = offered.iter().position(|&row| row == self.chosen);
        let next = if down {
            at.and_then(|at| offered.get(at + 1)).or(offered.first())
        } else if up {
            at.and_then(|at| at.checked_sub(1)).and_then(|before| offered.get(before)).or(offered.last())
        } else {
            None
        };
        if let Some(&next) = next {
            self.chosen = next;
        }
        let mut clicked = None;
        let title = match found.ty.as_str() {
            "" => tf!("The element of {input}", input = found.to),
            ty => tf!("The element of {input}: element {ty}", input = found.to, ty),
        };
        let area = egui::Area::new(egui::Id::unique(AREA)).order(egui::Order::Foreground).fixed_pos(corner).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(200.0);
                ui.label(RichText::new(title).small().weak());
                if rows.is_empty() {
                    ui.label(RichText::new(tf!("The function has no element: add one in the view {view}", view = tl!("Panel"))).weak());
                }
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    for (index, row) in rows.iter().enumerate() {
                        let text = RichText::new(format!("{}  {}", row.name, row.what)).monospace();
                        let response = ui.add_enabled(row.fits, egui::Button::selectable(index == self.chosen && row.fits, text));
                        let response = if row.fits { response } else { response.on_disabled_hover_text(refusal(&row.name)) };
                        if row.fits && index == self.chosen && (down || up) {
                            response.scroll_to_me(None);
                        }
                        if response.clicked() {
                            clicked = Some(index);
                        }
                    }
                });
            });
        });
        let picked = clicked.or(enter.then_some(self.chosen)).and_then(|at| rows.get(at)).filter(|row| row.fits);
        if let Some(row) = picked {
            return Closed::Picked(row.name.clone());
        }
        let fresh = std::mem::replace(&mut self.fresh, false);
        if !fresh && clicked_elsewhere(ctx, &area.response) {
            return Closed::Cancelled;
        }
        Closed::Open
    }
}

/// Whether `named`, as the drawing writes it, cut at its end (`…`) when it is long, is the element `name`.
fn names(named: &str, name: &str) -> bool {
    named == name || named.strip_suffix('…').is_some_and(|start| !start.is_empty() && name.starts_with(start))
}

/// The rows of the list: the elements that fit, in the order of the function (its panel, then its element parameters),
/// then the others.
fn rows(drawing: &Drawing, input: &ElementInput) -> Vec<Row> {
    let mut rows: Vec<Row> = drawing
        .nameable
        .iter()
        .enumerate()
        .map(|(at, found)| {
            let kind = if found.kind.is_empty() { tl!("element parameter") } else { found.kind.as_str() };
            let what = if found.ty.is_empty() { kind.to_owned() } else { format!("{kind}, {}", found.ty) };
            Row { name: found.name.clone(), what, fits: fits(drawing, input, at) }
        })
        .collect();
    rows.sort_by_key(|row| !row.fits);
    rows
}

impl Canvas {
    /// An element dragged from the view `Panel` of the same function (notation 2.6, #575): the inputs that take it are marked
    /// in `select.stroke`, the one under the pointer thicker, and one there that does not take it in `mark.invalid`, with the
    /// reason beside the pointer. The drop on an input that takes it names it there; anywhere else it does nothing.
    pub(crate) fn element_drop(&self, response: &Response, frame: &Frame, shown: &Shown, input: &mut Input) {
        let Some(dragged) = DragAndDrop::payload::<DraggedElement>(&frame.ctx) else { return };
        let drawing = &*frame.drawing;
        if dragged.function != drawing.function || !response.enabled() || shown.read_only.is_some() {
            return;
        }
        let Some(element) = drawing.nameable.iter().position(|found| found.name == dragged.element) else { return };
        let zoom = self.viewport.zoom;
        let visible = |within: Option<usize>| frame.visible(within);
        let offset_of = |placed: usize| frame.offset_of(Some(placed));
        let reach = |unit: Pos2| reach_on_a_node(drawing, &self.index, unit, zoom, &visible, REACH);
        let pointer = frame.ctx.pointer_latest_pos().filter(|_| response.contains_pointer()).map(|at| self.unit_at(at));
        let under = pointer.and_then(|unit| input_at(drawing, unit, reach(unit), &offset_of, &visible));
        if response.dnd_release_payload::<DraggedElement>().is_some() {
            let taken = under.and_then(|at| drawing.element_inputs.get(at)).filter(|found| fits(drawing, found, element));
            input.intents.extend(taken.map(|found| Intent::SetElement { to: found.to.clone(), element: Some(dragged.element.clone()) }));
            return;
        }
        let to_screen = |unit: Pos2| frame.rect.min + (unit.to_vec2() - self.viewport.origin) * zoom;
        let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique("labcraft-element-drop"));
        let painter = frame.ctx.layer_painter(layer).with_clip_rect(frame.rect);
        let (select, invalid) = (frame.theme.color("select.stroke"), frame.theme.color("mark.invalid"));
        for (at, found) in drawing.element_inputs.iter().enumerate() {
            let (here, takes) = (under == Some(at), fits(drawing, found, element));
            if !here && !takes {
                continue;
            }
            let stroke = egui::Stroke::new(if here { 2.0 } else { 1.0 }, if takes { select } else { invalid });
            let offset = offset_of(found.placed);
            if let Some(port) = found.port.and_then(|port| drawing.ports.get(port)) {
                // Not where the zoom leaves no terminal to drop on.
                if visible(port.within) && reach(centre(port)).is_some() {
                    painter.circle_stroke(to_screen(centre(port) + offset), ghost::ring_radius(zoom), stroke);
                }
            } else if let Some(face) = face_of(drawing, found.placed, &visible) {
                let face = face.translate(offset);
                let face = Rect::from_min_max(to_screen(face.min), to_screen(face.max));
                painter.rect_stroke(face, 0.0, stroke, egui::StrokeKind::Outside);
            }
            if let Some(unit) = pointer.filter(|_| here && !takes) {
                paint_note(&painter, frame.theme, to_screen(reason_at(unit)), refusal(&dragged.element), invalid);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use labcraft_diagram::{Drawing, ElementInput, Nameable};

    fn nameable(name: &str, ty: &str, kind: &str) -> Nameable {
        Nameable {
            name: name.to_owned(),
            ty: ty.to_owned(),
            kind: kind.to_owned(),
            control: !kind.is_empty(),
            in_signature: false,
            press: kind == "button",
        }
    }

    /// The rows, written by hand: those that fit first, in the order of the function, the others after, greyed.
    #[test]
    fn the_rows_that_fit_come_first() {
        let drawing = Drawing {
            nameable: vec![nameable("count", "i32", "numeric"), nameable("halt", "bool", "button"), nameable("go", "bool", "")],
            element_fits: vec![vec![false, true, true]],
            ..Drawing::default()
        };
        let input = ElementInput { to: "r.stop".to_owned(), fits: Some(0), ..ElementInput::default() };
        let rows: Vec<(String, String, bool)> = super::rows(&drawing, &input).into_iter().map(|row| (row.name, row.what, row.fits)).collect();
        let expected = [("halt", "button, bool", true), ("go", "element parameter, bool", true), ("count", "numeric, i32", false)];
        assert_eq!(rows, expected.map(|(name, what, fits)| (name.to_owned(), what.to_owned(), fits)));
    }

    /// A long name is cut in the drawing (`…`): the list still finds the element it names.
    #[test]
    fn a_name_cut_by_the_drawing_still_names_its_element() {
        assert!(super::names("halt", "halt") && !super::names("halt", "halted"));
        assert!(super::names("emergency_st…", "emergency_stop_button") && !super::names("emergency_st…", "lamp"));
        assert!(!super::names("…", "lamp") && !super::names("", "lamp"));
    }
}
