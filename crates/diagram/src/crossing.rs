//! What stands on the edge of a structure where a value crosses it (notation 5): a square across the edge, with a terminal
//! outside and a terminal inside. A full square passes the value on as it is; a hollow one says by its sign what the
//! structure does with it: a carry, the array that a `for` goes through, its range, a `collect`, a `last`.

use crate::graph::{Edge, Family, FrameTerminal, Terminal};
use crate::shape::{Paint, Shape, Token};
use crate::size::{self, Text};
use crate::{extent, style};

/// The corners of a square, in hundredths.
const RADIUS: i64 = 240;

/// The size of the `↻` of a carry, as high as the other signs, and how high its arrow stands on the baseline then, in Hack: 1017 of 2048.
const CARRY: u32 = 1300;
const CARRY_HEIGHT: i64 = CARRY as i64 * 1017 / 2048;

/// From the middle of the square of a value that crosses an edge to the centre of each of its terminals (notation 5): the
/// next line of the grid with the default values.
pub fn terminal_at() -> i64 {
    style::crossing() / 2 + style::terminal() / 2 - style::outline()
}

/// How far a terminal of a square reaches from its centre, on the side of its wire.
fn reach(family: Family) -> i64 {
    size::terminal_to(family, (0, 0), 1, false).iter().map(|shape| extent(shape).2).max().unwrap_or(0)
}

/// How far inside the edge the square of a value of this family there reaches, its terminal included.
pub fn reach_inside(inside: Family) -> i64 {
    terminal_at() + reach(inside)
}

/// The square of a value that crosses an edge, with its two terminals.
pub struct Crossing<'t> {
    edge: Edge,
    /// What it carries outside the structure, and inside.
    outside: Family,
    inside: Family,
    /// For a range, the text of its bounds, and how many of them a wire gives.
    bounds: Option<(&'t str, usize)>,
    /// Whether the line binds its output to `_`: its terminal outside is hollow, as that of a node (notation 3.1).
    ignored: bool,
    /// Whether nothing inside reads it, in which case its terminal inside is hollow (notation 5).
    unread: bool,
}

/// The shapes of a square: the square alone, which every zoom shows, then its terminals and its sign, which a small one
/// leaves out (notation 7).
#[derive(Default)]
pub struct Drawn {
    pub square: Vec<Shape>,
    pub fine: Vec<Shape>,
}

impl Drawn {
    pub fn join(&mut self, other: Drawn) {
        self.square.extend(other.square);
        self.fine.extend(other.fine);
    }

    /// Everything in one list, and which of it a small zoom leaves out.
    pub fn listed(self) -> (Vec<Shape>, (usize, usize)) {
        let (from, count) = (self.square.len(), self.fine.len());
        let mut shapes = self.square;
        shapes.extend(self.fine);
        (shapes, (from, from + count))
    }
}

/// The two chevrons of an array taken one element at a time, from the middle of its square, in hundredths.
pub const CLAUSE_SIGN: [[(i64, i64); 3]; 2] = [[(-260, -260), (0, 0), (-260, 260)], [(60, -260), (320, 0), (60, 260)]];

impl<'t> Crossing<'t> {
    /// That of a terminal of the frame of a loop; none when no value crosses there.
    pub fn of(found: &'t FrameTerminal) -> Option<Crossing<'t>> {
        let family = found.terminal.family;
        // A `for` takes an array apart, a `collect` makes one: one dimension more outside.
        let gathered = Family { dimensions: family.dimensions.saturating_add(1), ..family };
        found.crosses().then(|| Crossing {
            edge: found.edge,
            outside: if matches!(found.edge, Edge::In | Edge::Collect) { gathered } else { family },
            inside: family,
            bounds: (found.edge == Edge::Range).then(|| (found.start.as_deref().unwrap_or(".."), found.wired)),
            ignored: found.terminal.ignored,
            unread: found.terminal.seldom().unread,
        })
    }

    /// That of an outer value that the arms of a structure read, or of an output that they give.
    pub fn passing(terminal: &Terminal) -> Crossing<'static> {
        Crossing {
            edge: Edge::Notch,
            outside: terminal.family,
            inside: terminal.family,
            bounds: None,
            ignored: terminal.ignored,
            unread: terminal.seldom().unread,
        }
    }

    /// The text of a range and the width of its box, which grows outside with it, so that the name inside keeps its place.
    fn range(&self) -> Option<(Text, i64)> {
        let (text, _) = self.bounds?;
        let text = Text::new(text, size::any_text(), size::small());
        let width = (text.width + 2 * 300).max(style::crossing());
        Some((text, width))
    }

    /// How far outside the edge the centre of its terminal outside is; on the edge for a range written whole, which has none.
    pub fn outside_at(&self) -> i64 {
        if self.bounds.is_some_and(|(_, wired)| wired == 0) {
            return 0;
        }
        let grown = self.range().map_or(0, |(_, width)| width - style::crossing());
        terminal_at() + grown
    }

    /// How far it reaches outside the edge, its terminal there included.
    pub fn reach_outside(&self) -> i64 {
        let square = -extent(&self.square((0, 0))).0;
        if self.bounds.is_some_and(|(_, wired)| wired == 0) { square } else { square.max(self.outside_at() + reach(self.outside)) }
    }

    /// How far it reaches inside.
    pub fn reach_inside(&self) -> i64 {
        reach_inside(self.inside)
    }

    /// The box of its square, on the edge at `(x, y)`: across, down, its width and its height.
    pub fn area(&self, (x, y): (i64, i64)) -> (i64, i64, i64, i64) {
        let half = style::crossing() / 2;
        // Two wired bounds: a place more below, where the end enters; the text between the two terminals.
        let more = if self.bounds.is_some_and(|(_, wired)| wired > 1) { style::compact_pitch() } else { 0 };
        let width = self.range().map_or(2 * half, |(_, width)| width);
        (x + half - width, y - half, width, 2 * half + more)
    }

    /// Its square alone, on the edge at `at`.
    fn square(&self, at: (i64, i64)) -> Shape {
        let (x, y, width, height) = self.area(at);
        let token = size::wire_token(self.inside);
        let paint = if self.edge == Edge::Notch { Paint::fill(token) } else { Paint::both("node.fill", token, 150) };
        Shape::Rect { x, y, width, height, radius: RADIUS, paint }
    }

    /// Its shapes on the edge at `at`, the right edge of the structure when `right`.
    pub fn drawn(&self, (x, y): (i64, i64), right: bool) -> Drawn {
        let (left, top, width, height) = self.area((x, y));
        let square = vec![self.square((x, y))];
        let way = if right { 1 } else { -1 };
        let mut fine = Vec::new();
        // One terminal outside for each bound that a wire gives, none for a range written whole.
        for rank in 0..self.bounds.map_or(1, |(_, wired)| wired.min(2)) {
            let below = i64::try_from(rank).unwrap_or(0) * style::compact_pitch();
            fine.extend(size::terminal_to(self.outside, (x + way * self.outside_at(), y + below), way, self.ignored));
        }
        fine.extend(size::terminal_to(self.inside, (x - way * terminal_at(), y), -way, self.unread));
        match self.range() {
            Some((text, _)) => fine.push(text.centred(left + width / 2, top + height / 2, "node.title")),
            None => fine.extend(self.sign((x, y))),
        }
        Drawn { square, fine }
    }

    /// What the structure does with the value: `↻` for a carry, a pile for a `collect`, an arrow against a bar for a `last`,
    /// two chevrons for an array taken one element at a time. A passage has none.
    fn sign(&self, (x, y): (i64, i64)) -> Vec<Shape> {
        const INK: Token = "node.title";
        let line = |points: &[(i64, i64)]| Shape::Poly {
            points: points.iter().map(|(dx, dy)| (x + dx, y + dy)).collect(),
            closed: false,
            paint: Paint::stroke(INK, 120),
        };
        match self.edge {
            // The arrow stands on the baseline and is lower than a capital: centred as one, it would hang low in the square.
            Edge::Register => vec![Text::new("\u{21BB}", 1, CARRY).centred(x, y + CARRY_HEIGHT / 2 - size::half_cap(CARRY), INK)],
            Edge::Collect => [-270, 0, 270].map(|dy| line(&[(-320, dy), (320, dy)])).to_vec(),
            Edge::Last => vec![line(&[(-360, 0), (190, 0)]), line(&[(-20, -220), (200, 0), (-20, 220)]), line(&[(340, -300), (340, 300)])],
            Edge::In => CLAUSE_SIGN.map(|chevron| line(&chevron)).to_vec(),
            _ => Vec::new(),
        }
    }
}
