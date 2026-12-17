//! The list of the elements that an input can name (notation 2.6, #525): the argument of an element parameter, or the
//! element of a `ui.get` or a `ui.set`. The elements that fit come first; the others are greyed, with their type, so the
//! list says why they are not offered. A choice is `input.set_element`.

use egui::{Pos2, RichText, Vec2};
use labcraft_diagram::{Drawing, ElementInput, Holds};

use crate::fields::texts_of;
use crate::select::node_rect;
use crate::wiring::centre;

/// How near its terminal the pointer finds an input, in units.
const REACH: f32 = 6.0;

/// The input that names an element under `unit`, by its index in [`Drawing::element_inputs`]: the terminal of an element
/// parameter, or its tag (or its hole) left of it, level with it; a `ui.get` or a `ui.set` anywhere on its face.
/// `offset_of` moves a node where it glides.
pub(crate) fn input_at(drawing: &Drawing, unit: Pos2, offset_of: &dyn Fn(usize) -> Vec2, visible: &dyn Fn(Option<usize>) -> bool) -> Option<usize> {
    drawing.element_inputs.iter().position(|input| {
        let offset = offset_of(input.placed);
        let Some(port) = input.port.and_then(|port| drawing.ports.get(port)) else {
            // A node of `ui` in an arm that is not shown takes no click.
            let shown =
                drawing.groups.iter().find(|group| group.placed == Some(input.placed) && group.is_node()).is_some_and(|group| visible(group.within));
            return shown && node_rect(drawing, input.placed).is_some_and(|face| face.translate(offset).contains(unit));
        };
        if !visible(port.within) {
            return false;
        }
        let point = centre(port) + offset;
        if point.distance(unit) <= REACH {
            return true;
        }
        // A constant there by mistake, or a hole; the tag: a capsule left of the terminal, level with it.
        if port.constant.is_some_and(|area| crate::fields::units(area).translate(offset).expand(2.0).contains(unit)) {
            return true;
        }
        texts_of(drawing, input.placed).iter().any(|written| {
            let capsule = written.capsule.translate(offset);
            written.capsule != written.rect
                && capsule.max.x <= point.x + 2.0
                && (capsule.center().y - point.y).abs() <= 4.0
                && capsule.expand(2.0).contains(unit)
        })
    })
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
        let (down, up, enter, escape) = ctx.input_mut(|input| {
            (
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
                input.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
                input.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
                input.consume_key(egui::Modifiers::NONE, egui::Key::Escape),
            )
        });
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
            "" => format!("The element of {}", found.to),
            ty => format!("The element of {}: element {ty}", found.to),
        };
        let area = egui::Area::new(egui::Id::unique("labcraft-element-list")).order(egui::Order::Foreground).fixed_pos(corner).show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_min_width(200.0);
                ui.label(RichText::new(title).small().weak());
                if rows.is_empty() {
                    ui.label(RichText::new("The function has no element: add one in the view Panel").weak());
                }
                egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                    for (index, row) in rows.iter().enumerate() {
                        let text = RichText::new(format!("{}  {}", row.name, row.what)).monospace();
                        let response = ui.add_enabled(row.fits, egui::Button::selectable(index == self.chosen && row.fits, text));
                        let response = if row.fits {
                            response
                        } else {
                            response.on_disabled_hover_text(format!("{} is not of the type of this parameter", row.name))
                        };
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
        let clicked_elsewhere = ctx.input(|input| input.pointer.any_click().then(|| input.pointer.interact_pos()).flatten());
        if !fresh && clicked_elsewhere.is_some_and(|at| !area.response.rect.contains(at)) {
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
    let fitting = input.fits.and_then(|at| drawing.element_fits.get(at));
    let mut rows: Vec<Row> = drawing
        .nameable
        .iter()
        .enumerate()
        .map(|(at, found)| {
            let fits = fitting.is_none_or(|fitting| fitting.get(at).copied().unwrap_or(false));
            let kind = if found.kind.is_empty() { "element parameter" } else { found.kind.as_str() };
            let what = if found.ty.is_empty() { kind.to_owned() } else { format!("{kind}, {}", found.ty) };
            Row { name: found.name.clone(), what, fits }
        })
        .collect();
    rows.sort_by_key(|row| !row.fits);
    rows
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
