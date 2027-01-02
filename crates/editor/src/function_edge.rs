//! A wire from a terminal of a node over the edge of the frame of the function (notation 2.6, "A terminal made by a wire"): the drop makes an input
//! of the function on the left edge, or an output on the right edge, already wired, at the height of the drop, in one step. Nothing is written
//! before: the edge lights, and the square to come shows where the drop would put it.

use egui::{Pos2, Vec2};
use kit_i18n::tl;
use labcraft_diagram::{Drawing, Holds, Port, Refusal, occupied};

use crate::entering::{self, Side};
use crate::signature::{self, MadeByWire};
use crate::wiring::Rules;
use crate::{Intent, Theme, edge};

/// The edge of the function of its side, under a wire.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Making {
    made: MadeByWire,
    /// The height that the terminal would take, from the origin of the frame, in units, and the middle of its square on the canvas.
    y: i64,
    at: Pos2,
    /// From the top of the edge down to its bottom, in units.
    span: (f32, f32),
}

impl Making {
    /// Why a drop there writes nothing for the terminal `from` of the wire, with the modifiers and the settings `rules`.
    pub fn refusal(&self, from: &Port, rules: Rules) -> Option<Refusal> {
        let held = || (self.made.replaces && rules.replace_with_alt && !rules.alt).then(|| occupied(from));
        self.made.intent.as_ref().err().cloned().or_else(held)
    }

    /// How far the edge is from `at`, across, in units.
    pub fn away(&self, at: Pos2) -> f32 {
        (at.x - self.at.x).abs()
    }

    /// Where the wire ends as it shows, in units: at the terminal inside of the square; none when no square shows there.
    pub fn end(&self, from: &Port, rules: Rules) -> Option<Pos2> {
        let inside = if self.made.input { entering::terminal_at() } else { -entering::terminal_at() };
        self.refusal(from, rules).is_none().then(|| self.at + Vec2::new(inside, 0.0))
    }

    /// What a drop there asks, or why it is refused.
    pub fn intent(&self, from: &Port, rules: Rules) -> Result<Intent, Refusal> {
        match self.refusal(from, rules) {
            Some(refusal) => Err(refusal),
            None => self.made.intent.clone().map(|intent| signature::at_the_height(intent, self.y)),
        }
    }

    /// Whether the drop takes the place of a wire, which then retracts.
    pub fn replaces_a_wire(&self, from: &Port) -> bool {
        self.made.replaces && from.holds == Holds::Wire
    }
}

/// The edge of the function that a wire which makes `made` is over at `at`, within `reach`, both in units: the left one for an input, the right one
/// for an output.
pub(crate) fn under(drawing: &Drawing, made: &MadeByWire, (at, reach): (Pos2, f32)) -> Option<Making> {
    if signature::function_edge(drawing, at, reach)? != made.input {
        return None;
    }
    let (left, top, right, bottom) = signature::function_frame(drawing)?;
    let y = edge::height_on_the_function(drawing, made.input, at.y)?;
    let origin = drawing.bodies.first()?.origin.1 as f32 / 100.0;
    let at = Pos2::new(if made.input { left } else { right }, origin + y as f32);
    Some(Making { made: made.clone(), y, at, span: (top, bottom) })
}

/// Paints what a drop on `making` would make: the edge lit, and the square to come. What to say beside the pointer; none when the drop is refused.
pub(crate) fn paint(
    painter: &egui::Painter,
    making: &Making,
    from: &Port,
    rules: Rules,
    (theme, zoom): (Theme, f32),
    screen: &dyn Fn(Pos2) -> Pos2,
) -> Option<&'static str> {
    if making.refusal(from, rules).is_some() {
        return None;
    }
    let edge = [making.span.0, making.span.1].map(|y| screen(Pos2::new(making.at.x, y)));
    entering::light_edge(painter, edge, theme.color("select.stroke"), zoom);
    let middle = screen(making.at);
    if making.made.input {
        entering::paint_square(painter, middle, &[], Side::Right, (theme, zoom));
        Some(tl!("New input"))
    } else {
        // Nothing stands outside of an output of the function (notation 2).
        entering::paint_wired_square(painter, middle, &[], Side::Left, (theme, zoom));
        Some(tl!("New output"))
    }
}
