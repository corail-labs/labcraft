//! A wire drawn back from an input inside a structure, over the left edge of that structure (notation 2.6, "A value asked from inside"): the drop
//! brings a value to come in, a hole outside, in one step. Nothing is written before: the edge lights, and the square to come shows where the drop
//! would put it. Its counterpart on the right edge is [`crate::asking`].

use egui::{Pos2, Vec2};
use kit_i18n::tl;
use labcraft_diagram::{Drawing, Holds, Inlet, Port, Refusal, occupied};

use crate::entering::{self, Side};
use crate::wiring::Rules;
use crate::{Intent, Theme, signature};

/// The left edge of a structure under a wire drawn back from an input inside it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Inward {
    pub inlet: Inlet,
    /// The height that the notch would take, from the origin of the frame, in units, and the middle of its square on the canvas.
    y: i64,
    at: Pos2,
    /// From the top of the edge, under the header and the tabs, down to its bottom, in units.
    span: (f32, f32),
}

impl Inward {
    /// Why a drop there writes nothing for `input`, with the modifiers and the settings `rules`.
    pub fn refusal(&self, input: &Port, rules: Rules) -> Option<Refusal> {
        let held = || (self.inlet.replaces && rules.replace_with_alt && !rules.alt).then(|| occupied(input));
        self.inlet.refusal.clone().or_else(held)
    }

    /// How far the edge is from `at`, across, in units.
    pub fn away(&self, at: Pos2) -> f32 {
        (at.x - self.at.x).abs()
    }

    /// Where the wire ends as it shows, in units: at the terminal inside of the square; none when no square shows there.
    pub fn end(&self, input: &Port, rules: Rules) -> Option<Pos2> {
        self.refusal(input, rules).is_none().then(|| self.at + Vec2::new(entering::terminal_at(), 0.0))
    }

    /// What a drop there asks for `input`, or why it is refused. None in a frame that no command names.
    pub fn intent(&self, drawing: &Drawing, input: &Port, rules: Rules) -> Option<Result<Intent, Refusal>> {
        if let Some(refusal) = self.refusal(input, rules) {
            return Some(Err(refusal));
        }
        let node = drawing.placed.get(self.inlet.structure)?;
        Some(Ok(Intent::AskInput {
            structure: node.name.clone(),
            within: crate::frames::in_frame_of(drawing, node.body)?,
            name: signature::asked_name(drawing, input),
            y: self.y,
            to: input.name.clone(),
            arm: crate::fields::arm_of(input),
            replace: self.inlet.replaces,
        }))
    }

    /// Whether the drop takes the place of a wire, which then retracts.
    pub fn replaces_a_wire(&self, input: &Port) -> bool {
        self.inlet.replaces && input.holds == Holds::Wire
    }
}

/// The left edge that a wire drawn back from an input is over at `at`, within `reach`, both in units, among `inlets`: the nearest one shown, the
/// innermost of two at one place.
pub(crate) fn under(drawing: &Drawing, inlets: &[Inlet], (at, reach): (Pos2, f32), visible: &dyn Fn(Option<usize>) -> bool) -> Option<Inward> {
    let shown = inlets.iter().filter(|inlet| visible(inlet.within));
    let found = shown.filter_map(|inlet| Some((inlet, drawing.placed.get(inlet.structure)?)));
    let (inlet, node) = entering::nearest_edge(found, |node| node.x, (at, reach))?;
    let (y, at, span) = entering::square_to_come(node, inlet.edge, &inlet.taken, at.y);
    Some(Inward { inlet: inlet.clone(), y, at, span })
}

/// Paints what a drop on `inward` would make: the edge lit, and the square to come. What to say beside the pointer; none when the drop is refused.
pub(crate) fn paint(
    painter: &egui::Painter,
    inward: &Inward,
    input: &Port,
    rules: Rules,
    (theme, zoom): (Theme, f32),
    screen: &dyn Fn(Pos2) -> Pos2,
) -> Option<&'static str> {
    if inward.refusal(input, rules).is_some() {
        return None;
    }
    let edge = [inward.span.0, inward.span.1].map(|y| screen(Pos2::new(inward.at.x, y)));
    entering::light_edge(painter, edge, theme.color("select.stroke"), zoom);
    entering::paint_square(painter, screen(inward.at), &[], Side::Right, (theme, zoom));
    Some(tl!("New input"))
}
