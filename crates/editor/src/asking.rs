//! A wire drawn back from an input, over the right edge of a structure (notation 2.6, "An output asked from outside"): the drop gives the structure
//! an output that the input reads, with a hole inside, in one step. Nothing is written before: the edge lights, and the square to come shows where
//! the drop would put it.

use egui::{Pos2, Vec2};
use kit_i18n::tf;
use labcraft_diagram::{Drawing, Exit, Holds, Port, Refusal, goes_on_the_bottom_line, occupied, refusal_of_an_array, right_edge, style};

use crate::entering::{self, Side};
use crate::function_edge::{self, Making};
use crate::inward::{self, Inward};
use crate::parts::Sign;
use crate::wiring::{self, Rules};
use crate::{Intent, Made, Theme, signature};

/// The right edge of a structure under a wire drawn back from an input.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asking {
    pub exit: Exit,
    /// The height that the output would take, from the origin of the frame, in units; none where no entry of `layout` holds one.
    y: Option<i64>,
    /// The middle of its square on the canvas, in units; without a height, the place of the pointer on the edge.
    at: Pos2,
    /// From the top of the edge, under the header and the tabs, down to its bottom, in units.
    span: (f32, f32),
    /// What it makes, with Alt up, then down.
    makes: [Sign; 2],
    /// Why it does not take the array of a `collect`; none when it does, or can.
    no_array: Option<Refusal>,
}

/// What a drop there makes, and whether the wire is written though its type does not fit ("accept it").
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Gives {
    pub sign: Sign,
    pub accept_mismatch: bool,
}

impl Asking {
    /// What a drop there does for `input`, with the modifiers and the settings `rules`.
    pub fn does(&self, input: &Port, rules: Rules) -> Result<Gives, Refusal> {
        if let Some(refusal) = &self.exit.refusal {
            return Err(refusal.clone());
        }
        if self.exit.replaces && rules.replace_with_alt && !rules.alt {
            return Err(occupied(input));
        }
        let [up, down] = self.makes;
        // Alt that the replacement needs leaves the one that fits.
        let needed = self.exit.replaces && rules.replace_with_alt && !rules.accept_mismatch;
        let sign = if rules.alt && !(needed && self.misfit(down).is_some()) { down } else { up };
        match self.misfit(sign) {
            Some(refusal) if !rules.accept_mismatch => Err(refusal.clone()),
            misfit => Ok(Gives { sign, accept_mismatch: misfit.is_some() }),
        }
    }

    /// Why what `sign` makes has not the type of the input.
    fn misfit(&self, sign: Sign) -> Option<&Refusal> {
        self.no_array.as_ref().filter(|_| sign == Sign::Collect)
    }

    /// The height of the output that `sign` makes; none for one that stays on the bottom line, and where the placement chooses.
    fn height(&self, sign: Sign) -> Option<i64> {
        self.y.filter(|_| sign != Sign::Carry)
    }

    /// Where the wire ends as it shows, in units: at the terminal outside of the square; none when no square shows there.
    pub fn end(&self, input: &Port, rules: Rules) -> Option<Pos2> {
        let shows = self.does(input, rules).is_ok_and(|gives| self.height(gives.sign).is_some());
        shows.then(|| self.at + Vec2::new(entering::terminal_at(), 0.0))
    }

    /// How far the edge is from `at`, across, in units.
    pub fn away(&self, at: Pos2) -> f32 {
        (at.x - self.at.x).abs()
    }

    /// What a drop there asks for `input`, or why it is refused.
    pub fn intent(&self, drawing: &Drawing, input: &Port, rules: Rules) -> Option<Result<Intent, Refusal>> {
        let node = drawing.placed.get(self.exit.structure)?;
        let Gives { sign, accept_mismatch } = match self.does(input, rules) {
            Ok(gives) => gives,
            Err(refusal) => return Some(Err(refusal)),
        };
        let made = match sign {
            Sign::Collect => Made::Collect,
            Sign::Last => Made::Last,
            Sign::Carry => Made::Carry,
            // Each arm yields the hole: the first one names the command.
            Sign::Yield { .. } => Made::Yield { arm: drawing.bodies.get(*node.holds.first()?)?.arm.clone() },
        };
        Some(Ok(Intent::AskOutput {
            structure: node.name.clone(),
            made,
            name: signature::asked_name(drawing, input),
            y: self.height(sign),
            to: input.name.clone(),
            arm: crate::fields::arm_of(input),
            replace: self.exit.replaces,
            accept_mismatch,
        }))
    }

    /// Whether the drop takes the place of a wire, which then retracts.
    pub fn replaces_a_wire(&self, input: &Port) -> bool {
        self.exit.replaces && input.holds == Holds::Wire
    }

    /// What is said beside the pointer: what the drop makes, and with Alt up, what Alt does when it does something else that fits.
    fn says(&self, sign: Sign, rules: Rules) -> String {
        let other = self.makes[1];
        if matches!(sign, Sign::Yield { .. }) {
            sign.says().to_owned()
        } else if rules.alt || other == sign || (self.misfit(other).is_some() && !rules.accept_mismatch) {
            sign.makes()
        } else {
            tf!("{made}. Alt: {other}", made = sign.makes(), other = other.makes())
        }
    }
}

/// The right edge that a wire drawn back from `input` is over at `at`, within `reach`, both in units, among `exits`: the nearest one shown, the
/// innermost of two at one place.
pub(crate) fn under(
    drawing: &Drawing,
    exits: &[Exit],
    input: &Port,
    (at, reach): (Pos2, f32),
    visible: &dyn Fn(Option<usize>) -> bool,
) -> Option<Asking> {
    let shown = exits.iter().filter(|exit| visible(exit.within));
    let found = shown.filter_map(|exit| Some((exit, drawing.placed.get(exit.structure)?)));
    let (exit, node) = entering::nearest_edge(found, |node| node.x + node.width, (at, reach))?;
    let units = |value: i64| value as f32 / 100.0;
    let ((right, top, bottom), _) = right_edge(drawing, exit.structure, None)?;
    let y = crate::parts::height_of_a_drop(drawing, exit.structure, input, at.y);
    let &held = node.holds.first()?;
    let makes = if drawing.bodies.get(held)?.looping {
        [false, true].map(|alt| match wiring::passage_asked(drawing, input, held, alt) {
            "collect" => Sign::Collect,
            "carry" => Sign::Carry,
            _ => Sign::Last,
        })
    } else {
        [Sign::Yield { bottom_line: goes_on_the_bottom_line(drawing, exit.structure, input) }; 2]
    };
    Some(Asking {
        exit: exit.clone(),
        y,
        at: Pos2::new(units(right), y.map_or(at.y, |y| units(node.corner().1) + y as f32)),
        // Above the round corner.
        span: (units(top), units(bottom - style::radius())),
        makes,
        no_array: refusal_of_an_array(drawing, input),
    })
}

/// Paints what a drop on `asking` would make: the edge lit, and the square to come with its sign, where it has a height. What to say beside the
/// pointer; none when the drop is refused.
fn paint(
    painter: &egui::Painter,
    asking: &Asking,
    input: &Port,
    rules: Rules,
    (theme, zoom): (Theme, f32),
    screen: &dyn Fn(Pos2) -> Pos2,
) -> Option<String> {
    let Gives { sign, .. } = asking.does(input, rules).ok()?;
    let edge = [asking.span.0, asking.span.1].map(|y| screen(Pos2::new(asking.at.x, y)));
    entering::light_edge(painter, edge, theme.color("select.stroke"), zoom);
    if asking.height(sign).is_some() {
        entering::paint_square(painter, screen(asking.at), sign.lines(), Side::Right, (theme, zoom));
    }
    Some(asking.says(sign, rules))
}

/// The edge under a wire that a drop gives a new terminal, wired to where the wire starts: that of a structure, which a wire drawn back from an input
/// asks for the value, or that of the function.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Asks {
    /// The right edge of a structure outside of the input: an output of it.
    Output(Asking),
    /// The left edge of a structure around the input: an input of it.
    Input(Inward),
    /// The edge of the function: an input of it from an input, an output from an output.
    Function(Making),
}

impl Asks {
    /// The nearer one to `at` of the two that are within reach, as in a narrow structure.
    pub fn nearer(at: Pos2, asking: Option<Asking>, inward: Option<Inward>) -> Option<Asks> {
        match (asking, inward) {
            (Some(asking), Some(inward)) if asking.away(at) < inward.away(at) => Some(Asks::Output(asking)),
            (_, Some(inward)) => Some(Asks::Input(inward)),
            (asking, None) => asking.map(Asks::Output),
        }
    }

    /// How far the edge is from `at`, across, in units.
    pub fn away(&self, at: Pos2) -> f32 {
        match self {
            Asks::Output(asking) => asking.away(at),
            Asks::Input(inward) => inward.away(at),
            Asks::Function(making) => making.away(at),
        }
    }

    /// Why a drop there writes nothing for `input`, where the wire starts, with the modifiers and the settings `rules`.
    pub fn refusal(&self, input: &Port, rules: Rules) -> Option<Refusal> {
        match self {
            Asks::Output(asking) => asking.does(input, rules).err(),
            Asks::Input(inward) => inward.refusal(input, rules),
            Asks::Function(making) => making.refusal(input, rules),
        }
    }

    /// Where the wire ends as it shows, in units; none when no square shows there.
    pub fn end(&self, input: &Port, rules: Rules) -> Option<Pos2> {
        match self {
            Asks::Output(asking) => asking.end(input, rules),
            Asks::Input(inward) => inward.end(input, rules),
            Asks::Function(making) => making.end(input, rules),
        }
    }

    /// What a drop there asks for `input`, or why it is refused.
    pub fn intent(&self, drawing: &Drawing, input: &Port, rules: Rules) -> Option<Result<Intent, Refusal>> {
        match self {
            Asks::Output(asking) => asking.intent(drawing, input, rules),
            Asks::Input(inward) => inward.intent(drawing, input, rules),
            Asks::Function(making) => Some(making.intent(input, rules)),
        }
    }

    /// Whether the drop takes the place of a wire, which then retracts.
    pub fn replaces_a_wire(&self, input: &Port) -> bool {
        match self {
            Asks::Output(asking) => asking.replaces_a_wire(input),
            Asks::Input(inward) => inward.replaces_a_wire(input),
            Asks::Function(making) => making.replaces_a_wire(input),
        }
    }

    /// Paints what a drop there would make. What to say beside the pointer; none when the drop is refused.
    pub fn paint(&self, painter: &egui::Painter, input: &Port, rules: Rules, look: (Theme, f32), screen: &dyn Fn(Pos2) -> Pos2) -> Option<String> {
        match self {
            Asks::Output(asking) => paint(painter, asking, input, rules, look, screen),
            Asks::Input(inward) => inward::paint(painter, inward, input, rules, look, screen).map(str::to_owned),
            Asks::Function(making) => function_edge::paint(painter, making, input, rules, look, screen).map(str::to_owned),
        }
    }
}
