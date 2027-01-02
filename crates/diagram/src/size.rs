//! Step 2 (`docs/architecture.md`, 11.3): the size of each node in its view, compact or standard (notation 3.1, 3.2),
//! every text cut in cells by `types::text`, and the shapes of the node around its block. All in hundredths of a unit,
//! relative to the top-left corner of the block, which is what `node x at (40, 80)` places (spec 11).

use std::cell::RefCell;
use std::collections::HashMap;

use labcraft_graph::{BandPlace, BlockSide, IconShape as Written, Numeral, NumeralKind};
use labcraft_types::text::{self, ShownText};
use labcraft_types::{Interner, cut_text};

use crate::block::Block;
use crate::colour::Inks;
use crate::constant::{self, Constant, ConstantBox};
use crate::graph::{Base, Family, Glyph, Kind, Node, PerValue, Terminal, Unknown};
use crate::shape::{Area, COARSE_NODE, Colour, Detail, IconDrawing, IconDrawn, IconItem, IconShape, Paint, Run, Shape, Token, token_of};
use crate::style;
use labcraft_check::outline::{Drawn, Frame, crossing, draw};
use labcraft_check::places::Slot as _;
use labcraft_check::primitives::PrimitiveLibrary;

/// The three sizes of text (notation 2.3), in force.
pub fn large() -> u32 {
    u32::try_from(style::large()).unwrap_or(1200)
}

pub fn medium() -> u32 {
    u32::try_from(style::medium()).unwrap_or(1100)
}

pub fn small() -> u32 {
    u32::try_from(style::small()).unwrap_or(900)
}

/// The name on a compact block, the label of an oblong (notation 3.2), in force.
pub fn label_size() -> u32 {
    u32::try_from(style::label()).unwrap_or(1000)
}

/// How many cells of text at `size` hold in `width`, both in hundredths of a unit.
pub fn cells_in(width: i64, size: u32) -> u64 {
    if width <= 0 {
        return 0;
    }
    let per_cell = text::width(1, size).unwrap_or(i64::MAX).max(1);
    let mut cells = u64::try_from(width / per_cell).unwrap_or(0).saturating_add(2);
    while cells > 0 && text::width(cells, size).is_none_or(|taken| taken > width) {
        cells -= 1;
    }
    cells
}

/// The width of a compact block (notation 3.2), whatever its name, its band or its lines.
pub fn block_width() -> i64 {
    up(style::square())
}

/// The cells of a line of the name of a compact block: between its terminals, which straddle its edges (notation 3.2).
pub fn name_cells() -> u64 {
    cells_in(block_width() - style::terminal(), label_size())
}

/// How far a terminal on an edge of a node reaches into it (notation 4.1): half of it, and the brackets of an array.
fn reach_in(family: Family) -> i64 {
    let half = style::terminal() / 2;
    if family.dimensions == 0 { half } else { half + 250 * i64::from(family.dimensions.min(4)) + 60 }
}

/// How far the text of the band of `node` keeps from the left and the right edges of its block (notation 3.2): past the
/// terminal of its first line on that side, which is beside the band, or half a terminal where it has none, and past the
/// chevron of `after:` on the top edge on the left, then the padding of an oblong label.
pub fn band_insets(node: &Node<'_>) -> (i64, i64) {
    let first = lines(&node.inputs, &node.outputs).into_iter().next().unwrap_or((None, None));
    let reach = |terminal: Option<&Terminal>| terminal.map_or(style::terminal() / 2, |terminal| reach_in(terminal.family));
    let mut left = reach(first.0.and_then(|input| node.inputs.get(input)));
    if node.after {
        left = left.max(style::grid() + style::terminal() / 2);
    }
    let right = reach(first.1.and_then(|output| node.outputs.get(output)));
    (left + style::label_padding(), right + style::label_padding())
}

/// The cells of the band of a block `width` wide (notation 3.2): what its insets leave; never less than one, `…`.
pub fn band_cells(width: i64, (left, right): (i64, i64)) -> u64 {
    cells_in(width - left - right, small()).max(1)
}

/// The width of the block of a node in compact view, which its band takes (notation 3.2): an oblong is as wide as its
/// label, every other block `node.square`.
pub fn band_room(node: &Node<'_>) -> i64 {
    match &node.kind {
        Kind::Construction { ty, .. } => oblong_width(&[Text::new(ty, label_line(), label_size())]),
        Kind::Variant { ty, variant, .. } => {
            oblong_width(&[Text::new(ty, label_line(), label_size()), Text::new(variant, label_line(), label_size())])
        }
        _ => block_width(),
    }
}

/// An oblong: as wide as its label with `node.label_padding` on each side, `node.square` at least (notation 3.2).
fn oblong_width(label: &[Text]) -> i64 {
    up(style::square().max(label_width(label) + 2 * style::label_padding()))
}

/// A text that no other rule cuts (notation 2.3), in code points.
pub fn any_text() -> u64 {
    u64::try_from(style::any_text()).unwrap_or(40)
}

/// A line of a label, a band (notation 3.2).
pub fn label_line() -> u64 {
    u64::try_from(style::label_line()).unwrap_or(12)
}

/// The name of an element under a node of `ui` (notation 3.2).
pub fn element_cells() -> u64 {
    u64::try_from(style::element_name()).unwrap_or(14)
}

/// From the bottom edge of a node of `ui` to the line of the name of its element: past the outline of a node at fault, which
/// goes 4 from the block (`marks.around`, `marks.width`).
const UNDER_A_BLOCK: i64 = 500;

/// A constant, but a text, in its box (notation 2.7).
pub fn compact_constant() -> u64 {
    u64::try_from(style::compact_constant()).unwrap_or(8)
}

/// A text constant in its box (notation 2.7).
pub fn compact_text() -> u64 {
    u64::try_from(style::compact_text()).unwrap_or(12)
}

/// A text cut and measured.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub shown: ShownText,
    pub size: u32,
    pub width: i64,
}

impl Text {
    pub fn new(raw: &str, max: u64, size: u32) -> Text {
        let shown = text::show(raw, max);
        Text::measured(shown, size)
    }

    pub fn measured(shown: ShownText, size: u32) -> Text {
        let width = text::width(shown.cells, size).unwrap_or(i64::MAX / 4);
        Text { shown, size, width }
    }

    /// The text at `x`, its capitals centred on `middle` (notation 2.3).
    pub fn at(&self, x: i64, middle: i64, token: Token) -> Shape {
        Shape::Text {
            x,
            y: middle + half_cap(self.size),
            size: self.size,
            width: self.width,
            runs: self.shown.runs.iter().map(|(ink, run)| Run { token: token_of(*ink, token), text: run.clone() }).collect(),
            detail: Detail::Label,
            ground: None,
        }
    }

    /// The same, shown from the zoom of `detail` on the canvas (notation 7).
    pub fn shown_from(&self, x: i64, middle: i64, token: Token, detail: Detail) -> Shape {
        let mut shape = self.at(x, middle, token);
        if let Shape::Text { detail: slot, .. } = &mut shape {
            *slot = detail;
        }
        shape
    }

    pub fn centred(&self, centre: i64, middle: i64, token: Token) -> Shape {
        self.at(centre - self.width / 2, middle, token)
    }
}

/// From the middle of a line to the baseline of its text of `size`: its capitals centred on the middle (notation 2.3).
pub(crate) fn half_cap(size: u32) -> i64 {
    (text::scale(u64::from(text::CAP_HEIGHT), size).unwrap_or(0) + 1) / 2
}

/// The height of a line of text: 2384/2048 of its size (notation 2.3).
pub fn line_height(size: u32) -> i64 {
    text::scale(u64::from(text::ASCENT + text::DESCENT), size).unwrap_or(0)
}

pub fn up(value: i64) -> i64 {
    up_to(value, style::grid())
}

/// `value` rounded up to a whole number of `step`.
pub fn up_to(value: i64, step: i64) -> i64 {
    let rest = value.rem_euclid(step.max(1));
    if rest == 0 { value } else { value.saturating_add(step.max(1) - rest) }
}

pub use labcraft_check::places::{Line, lines};

/// A terminal off its default side (`Sized::lanes`): that side, the lane of its wire above the block (below it for the
/// bottom side, counted up from the bottom of what the node reserves there), and how far beside its side the wire runs
/// up to that lane, one wire gap more for each terminal before it on that side, and past the pills of wires on the right
/// side that it passes (#680).
pub type Lane = (BlockSide, i64, i64);

/// What the drawing of one node gives: its block and the shapes around it, relative to the top-left of the block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sized {
    pub width: i64,
    pub height: i64,
    /// How far the shapes reach beyond the block: above (its label), to the left (pills), to the right.
    pub above: i64,
    /// How far the frame of a structure grows above its block, beyond `above` (spec 11: a frame that grows upward keeps
    /// its origin): the placement of its body does not count it, so the structure stays where it is, and the frame of
    /// its body grows upward to hold it.
    pub over: i64,
    /// How far the frame of a structure grows left of the corner that its entry places (spec 11: a frame that grows to
    /// the left keeps its origin): its block starts that much further left, and `width` counts it.
    pub back: i64,
    /// How far the shapes reach below the block: the pills and the lanes of its bottom side, then the label of a block
    /// with a top side, drawn under them (notation 3.2).
    pub below: i64,
    /// How far the lanes of its bottom side reach below the block, under its pills: the label goes under them (#254).
    pub lanes_below: i64,
    /// A terminal on its top side: its label goes below it (notation 3.2).
    pub top_side: bool,
    /// For a structure, the size its content needs, from its corner, whatever its `frame … size` entry (spec 11): the
    /// least that a resize writes.
    pub least: (i64, i64),
    pub left: i64,
    pub right: i64,
    pub shapes: Vec<Shape>,
    /// The centre of each terminal, in the order of the node's inputs and outputs, from the top-left of the block.
    pub inputs: Vec<(i64, i64)>,
    pub outputs: Vec<(i64, i64)>,
    /// The centre of the `after:` terminal, when the node has one.
    pub order: Option<(i64, i64)>,
    /// The box of what that `after:` names and `check` does not know (notation 3.4).
    pub waits_on: Option<Area>,
    /// Where it would stand on a call that has none (notation 2.7, "The first `after:` of a node"): the editor shows it on
    /// hover and while a wire is drawn.
    pub latent_order: Option<(i64, i64)>,
    /// Where an order wire from its label starts: right after the label, at its middle.
    pub label_end: Option<(i64, i64)>,
    /// The box of its label (`#close:`), its line as tall as `text.medium` sets it, from the top-left of the block: what
    /// the free segments of a wire go round, as they go round the block (notation 3.2, #685).
    pub label: Option<Area>,
    /// The box of the name of the element under a node of `ui`, likewise (notation 3.2).
    pub caption: Option<Area>,
    /// A `match` or a `handle` in tabs: the wires in its margins that each arm draws, from the top-left of the block.
    pub arms: Vec<Vec<Shape>>,
    /// For each input, where the pills of its wires stand, in the order of the text: how far left of the terminal each
    /// starts, further when it steps past the pill of a neighbour (notation 3.2), less than nothing right of a terminal of
    /// the right side (#680), and how far below the terminal its middle is: 0 on the left and the right, above or below the
    /// block on the top or the bottom side (#568).
    pub reaches: Reaches,
    /// The box of the constant written on each input, or of the tag of the element that it names, by input, and that of a named
    /// constant: `(x, y, width, height)` from the top-left of the block (notation 2.7, 3.1).
    pub constants: Vec<Option<Area>>,
    pub value: Option<Area>,
    /// The box of the name of a named constant or a folded construction that shows it, from the top-left of the block.
    pub name: Option<Area>,
    /// The box of the category of `errors.make` or `errors.raise_if`, from the top-left of the block (notation 2.7).
    pub category: Option<Area>,
    /// For the terminals off their default side (spec 11.2), by input and by output: that side, and the lane of its wire
    /// above the block, from the top of what the node reserves for them (`above`), 8 apart, so that no two of its wires
    /// share a segment.
    pub lanes: (Vec<Option<Lane>>, Vec<Option<Lane>>),
    /// The places of a block that the lines of its section hold (spec 11.2), for the editor.
    pub held: Vec<(BlockSide, u32)>,
    /// How far its outline reaches outside the block on the left, the right, the top and the bottom (spec 11.4).
    pub reach: (i64, i64, i64, i64),
    /// Its plain rectangle below the coarse zoom (notation 7): the colours of a compact block, [`COARSE_NODE`] otherwise.
    pub coarse: Paint,
    /// For an enlarged array that scrolls, each of its lines, from the top-left of the block, as if its box showed them all
    /// from its top (notation 2.7, "Size"); empty otherwise.
    pub rows: Vec<Vec<Shape>>,
}

impl Sized {
    /// The level of the lane `lane` of a terminal on `side`, off its default side, for a node at `y`: counted down from
    /// the top of what the node reserves above the block, or up from the bottom of its lanes below it for the bottom
    /// side, above the label that goes under them (#254).
    pub fn lane_level(&self, side: BlockSide, lane: i64, y: i64) -> i64 {
        if side == BlockSide::Bottom { y + self.height + self.lanes_below - lane } else { y - self.above + lane }
    }

    /// How far the node reaches above the corner of its block: its label, and what the frame of a structure grows
    /// upward.
    pub fn reach_up(&self) -> i64 {
        self.above + self.over
    }

    pub fn new(width: i64, height: i64, shapes: Vec<Shape>) -> Sized {
        Sized {
            width,
            height,
            above: 0,
            below: 0,
            lanes_below: 0,
            top_side: false,
            over: 0,
            back: 0,
            least: (0, 0),
            left: 0,
            right: 0,
            shapes,
            inputs: Vec::new(),
            outputs: Vec::new(),
            order: None,
            waits_on: None,
            latent_order: None,
            label_end: None,
            label: None,
            caption: None,
            arms: Vec::new(),
            reaches: Vec::new(),
            constants: Vec::new(),
            value: None,
            name: None,
            category: None,
            lanes: (Vec::new(), Vec::new()),
            held: Vec::new(),
            reach: (0, 0, 0, 0),
            coarse: COARSE_NODE,
            rows: Vec::new(),
        }
    }
}

thread_local! {
    /// The mode of color by type (notation 4.3) in force on this thread, for the time of [`by_type`].
    static BY_TYPE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `work` with the mode of color by type `on` on this thread, then puts back the mode that was.
pub fn by_type<R>(on: bool, work: impl FnOnce() -> R) -> R {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            BY_TYPE.with(|mode| mode.set(self.0));
        }
    }
    let _restore = Restore(BY_TYPE.with(|mode| mode.replace(on)));
    work()
}

/// The token of a data family in the mode of color by type (notation 4.3): none for the others, which keep theirs.
fn type_token(family: Family) -> Option<Token> {
    if !BY_TYPE.with(std::cell::Cell::get) {
        return None;
    }
    match family.base {
        Base::Number => Some("type.number"),
        Base::Bool => Some("type.boolean"),
        Base::Text => Some("type.text"),
        Base::Enum => Some("type.enum"),
        Base::Struct => Some("type.struct"),
        Base::Function => Some("type.function"),
        Base::Session | Base::Queue | Base::Notifier | Base::Error | Base::Order | Base::Unknown => None,
    }
}

/// The paint of a terminal's family (notation 4.1); in the mode of color by type, that of its family (4.3), an array
/// that of its element.
pub fn wire_token(family: Family) -> Token {
    match family.base {
        Base::Session => "wire.resource",
        Base::Queue | Base::Notifier => "wire.channel",
        Base::Error => "wire.error",
        _ => type_token(family).unwrap_or("wire.data"),
    }
}

/// The paint of the name of a wire (notation 4): muted, or in the mode of color by type the colour of its family (4.3).
pub fn name_token(family: Family) -> Token {
    type_token(family).unwrap_or("ink.muted")
}

/// How a wire of a family is drawn (notation 4.1); `core` is the fill of the frame it runs in.
pub fn wire_style(family: Family, core: Token) -> crate::shape::WireStyle {
    use crate::shape::{Pattern, WireStyle};
    let token = wire_token(family);
    let ticks = family.dimensions.min(3);
    let ground = core;
    let style = match family.base {
        Base::Struct => WireStyle { token, width: style::width_struct(), pattern: Pattern::Solid, core: Some(core), ticks, ground },
        Base::Session => WireStyle { token, width: style::width_session(), pattern: Pattern::Solid, core: None, ticks, ground },
        Base::Queue => WireStyle { token, width: style::width_queue(), pattern: Pattern::Beads, core: Some(core), ticks, ground },
        Base::Notifier => WireStyle { token, width: style::width_notifier(), pattern: Pattern::Dashed, core: None, ticks, ground },
        Base::Error => WireStyle { token, width: style::width_error(), pattern: Pattern::Chevrons, core: None, ticks, ground },
        Base::Order => WireStyle { token: "wire.order", width: style::width_order(), pattern: Pattern::Dotted, core: None, ticks: 0, ground },
        Base::Function => WireStyle { token, width: style::width_function(), pattern: Pattern::DashDot, core: None, ticks, ground },
        Base::Number | Base::Bool | Base::Text | Base::Enum | Base::Unknown => {
            WireStyle { token, width: style::width_data(), pattern: Pattern::Solid, core: None, ticks, ground }
        }
    };
    // An array is as wide as a struct, and 4, at least, so that its ticks are cut into it rather than sticking out.
    if ticks > 0 { WireStyle { width: style.width.max(style::width_struct()).max(400), ..style } } else { style }
}

/// A terminal centred on `(x, y)`, its shape telling its family (notation 4.1), at `scale` percent.
pub fn terminal(family: Family, x: i64, y: i64, scale: i64, ignored: bool) -> Vec<Shape> {
    terminal_with(family, (x, y), scale, ignored, &[-1, 1])
}

/// A terminal against the square of a value that crosses an edge (notation 5), its wire on its right when `way` is 1, on its
/// left when it is -1: that of an array has its brackets on that side alone, the square being on the other.
pub fn terminal_to(family: Family, at: (i64, i64), way: i64, ignored: bool) -> Vec<Shape> {
    terminal_with(family, at, 100, ignored, &[way])
}

/// [`terminal`], the brackets of an array on `sides`.
fn terminal_with(family: Family, (x, y): (i64, i64), scale: i64, ignored: bool, sides: &[i64]) -> Vec<Shape> {
    let half = style::terminal() * scale / 200;
    let token = wire_token(family);
    let paint = if ignored { Paint::both("node.fill", token, 120) } else { Paint::fill(token) };
    let mut shapes = match family.base {
        Base::Number | Base::Unknown => vec![Shape::Circle { x, y, radius: half, paint }],
        Base::Bool => vec![Shape::Poly { points: vec![(x, y - half), (x + half, y), (x, y + half), (x - half, y)], closed: true, paint }],
        Base::Text => vec![Shape::Rect { x: x - half, y: y - half * 7 / 10, width: 2 * half, height: half * 14 / 10, radius: 0, paint }],
        Base::Enum => vec![Shape::Poly { points: vec![(x - half, y - half), (x + half, y), (x - half, y + half)], closed: true, paint }],
        Base::Struct => {
            vec![Shape::Circle { x, y, radius: half, paint: Paint::both("node.fill", token, 150) }, Shape::Circle { x, y, radius: half / 2, paint }]
        }
        Base::Session => vec![Shape::Rect { x: x - half, y: y - half, width: 2 * half, height: 2 * half, radius: 0, paint }],
        // Two bars across, `‖`, a third of its width each and a third between them.
        Base::Queue => {
            let bar = 2 * half / 3;
            [x - half, x + half - bar]
                .into_iter()
                .map(|left| Shape::Rect { x: left, y: y - half, width: bar, height: 2 * half, radius: 0, paint })
                .collect()
        }
        Base::Notifier => vec![Shape::Circle { x, y, radius: half, paint: Paint::both("node.fill", token, 150) }],
        Base::Error => {
            vec![Shape::Poly { points: vec![(x - half, y - half), (x + half, y), (x - half, y + half), (x - half / 3, y)], closed: true, paint }]
        }
        // On a disc of the fill of a node, as a hollow terminal is, which hides the end of its wire.
        Base::Function => vec![Shape::Circle { x, y, radius: half, paint: Paint::fill("node.fill") }, function_terminal(x, y, half, token)],
        Base::Order => vec![order_terminal(x, y)],
    };
    if family.dimensions > 0 {
        // In brackets, one pair per dimension.
        for dimension in 0..i64::from(family.dimensions.min(4)) {
            let gap = half + 250 + dimension * 250;
            for side in sides {
                let edge = x + side * gap;
                shapes.push(Shape::Poly {
                    points: vec![(edge - side * 200, y - half), (edge, y - half), (edge, y + half), (edge - side * 200, y + half)],
                    closed: false,
                    paint: Paint::stroke(token, 120),
                });
            }
        }
    }
    shapes
}

/// The terminal of a function reference, `ƒ` in the paint of its wire (notation 4.1): the glyph of the notation's font,
/// its ink as tall as the other terminals are across, `2 * half`, centred on `(x, y)`, and shown at every zoom as they are. A
/// letter, it is never turned. In the square of a value that crosses an edge, larger, it is its sign (5).
pub(crate) fn function_terminal(x: i64, y: i64, half: i64, token: Token) -> Shape {
    let (above, below) = (u64::from(text::FUNCTION_INK_ABOVE), u64::from(text::FUNCTION_INK_BELOW));
    let ink = i64::from(text::FUNCTION_INK_ABOVE + text::FUNCTION_INK_BELOW);
    let size = u32::try_from(2 * half * i64::from(text::UNITS_PER_EM) / ink).unwrap_or(0);
    let scaled = |font_units: u64| text::scale(font_units, size).unwrap_or(0);
    Shape::Text {
        x: x - scaled(u64::from(text::FUNCTION_INK_WIDE) / 2),
        // The middle of the ink, above the baseline, on `y`.
        y: y + scaled(above.saturating_sub(below) / 2),
        size,
        width: text::width(1, size).unwrap_or(0),
        runs: vec![Run { token, text: text::FUNCTION_GLYPH.to_string() }],
        detail: Detail::Title,
        ground: None,
    }
}

/// The terminal of an input (`input`) or an output on `side`: on the top or the bottom side, turned a quarter about its
/// centre, pointing the way its data go, into the block for an input, out of it for an output (notation 3.2, 4.1).
fn terminal_on(side: BlockSide, input: bool, family: Family, (x, y): (i64, i64), ignored: bool) -> Vec<Shape> {
    let drawn = terminal(family, x, y, 100, ignored);
    match side {
        BlockSide::Top | BlockSide::Bottom => turned(drawn, x, y, (side == BlockSide::Top) == input),
        BlockSide::Left | BlockSide::Right => drawn,
    }
}

/// Shapes turned a quarter about `(x, y)`: `clockwise` points what points right down.
fn turned(shapes: Vec<Shape>, x: i64, y: i64, clockwise: bool) -> Vec<Shape> {
    let turn = |(px, py): (i64, i64)| if clockwise { (x - (py - y), y + (px - x)) } else { (x + (py - y), y - (px - x)) };
    shapes
        .into_iter()
        .map(|shape| match shape {
            Shape::Poly { points, closed, paint } => Shape::Poly { points: points.into_iter().map(turn).collect(), closed, paint },
            Shape::Rect { x: rx, y: ry, width, height, radius, paint } => {
                let (cx, cy) = (rx + width / 2, ry + height / 2);
                let (nx, ny) = turn((cx, cy));
                Shape::Rect { x: nx - height / 2, y: ny - width / 2, width: height, height: width, radius, paint }
            }
            other => other,
        })
        .collect()
}

/// The order terminal of `after:`, a hollow chevron (notation 4.1).
pub fn order_terminal(x: i64, y: i64) -> Shape {
    let half = style::terminal() / 2;
    Shape::Poly { points: vec![(x - half, y - half), (x + half, y), (x - half, y + half)], closed: false, paint: Paint::stroke("wire.order", 150) }
}

/// The token of a hole, its pill and its `?` (notation 2.5), and of a name that `check` does not know (3.4).
pub const HOLE_TOKEN: Token = "mark.invalid";

/// The pill of a wire just before its reader: a field it reads (notation 3.3), or a conversion: its arrow, and what it
/// arrives in, in `mark.coercion` on a ground without outline, never a round mark (notation 4.2). `unknown`: a name that `check`
/// does not know (3.4).
pub fn wire_pill(text: &Text, x: i64, middle: i64, conversion: bool, unknown: bool) -> Vec<Shape> {
    let (radius, paint, ink) = if unknown {
        (style::pill_height() / 2, Paint::both("pill.fill", HOLE_TOKEN, style::outline()).dashed(), HOLE_TOKEN)
    } else if conversion {
        (style::radius(), Paint::fill("pill.fill"), "mark.coercion")
    } else {
        (style::pill_height() / 2, Paint::both("pill.fill", "pill.stroke", style::outline()), "pill.text")
    };
    vec![
        Shape::Rect { x, y: middle - style::pill_height() / 2, width: pill_width(text), height: style::pill_height(), radius, paint },
        text.at(x + style::padding(), middle, ink),
    ]
}

/// How far the box of [`unknown_name`] goes past its text on each side.
pub(crate) const AROUND_A_NAME: i64 = 200;

/// A name that `check` does not know, in a place that shows it as a text (notation 3.4): from `x`, its ink and the dashed box
/// around it those of a hole.
pub fn unknown_name(text: &Text, x: i64, middle: i64, detail: Detail) -> Vec<Shape> {
    boxed_name(text, x, middle, AROUND_A_NAME, detail)
}

/// [`unknown_name`], whose box goes past its text by `past` on each side.
fn boxed_name(text: &Text, x: i64, middle: i64, past: i64, detail: Detail) -> Vec<Shape> {
    let height = line_height(text.size);
    let paint = Paint::both("pill.fill", HOLE_TOKEN, style::outline()).dashed();
    let (width, radius) = (text.width + 2 * past, height / 2);
    let around = Shape::Rect { x: x - past, y: middle - height / 2, width, height, radius, paint };
    vec![around, text.shown_from(x, middle, HOLE_TOKEN, detail)]
}

pub fn pill_width(text: &Text) -> i64 {
    text.width + 2 * style::padding()
}

/// The width of the pill of a wire that says `text`, and half its height.
pub(crate) fn pill_size(text: &str) -> (i64, i64) {
    (pill_width(&Text::new(text, label_line(), medium())), style::pill_height() / 2)
}

/// The name of a compact block, the last segment of what it calls, on two lines at most of `max` cells (notation 3.2):
/// on one line when it holds; else cut at an underscore, which is not drawn, when both parts hold, the cut whose longer
/// line is the shortest, the first on a tie; else the first line as far as the last underscore that it holds and the
/// rest on the second; else, when the first word does not hold, that word on the first line and the rest on the second,
/// each cut by `…`; else, a single word, two halves as even as the graphemes allow, the first the longer, or, when it
/// needs more than two lines, the first line as far as it holds and the rest cut by `…`. A word is never cut to leave a
/// letter alone (`set / tle`, not `settl / e`).
pub fn label_lines(name: &str, max: u64) -> Vec<Text> {
    // The first 200 code points: no line of more than `max` cells is drawn anyway.
    let name = cut_text(name);
    if max == 0 || name.is_empty() {
        return Vec::new();
    }
    let line = |part: &str| Text::new(part, max, label_size());
    let total = text::cells(&name);
    if total <= max {
        return vec![line(&name)];
    }
    // Each underscore that is a grapheme of its own, with the cells before it: one pass, whatever the underscores.
    let mut best: Option<(u64, usize)> = None;
    let mut first_underscore: Option<usize> = None;
    let (mut at, mut before) = (0usize, 0u64);
    for grapheme in text::graphemes(&name) {
        let cells = text::cells(grapheme);
        if grapheme == "_" && at > 0 && at + 1 < name.len() {
            first_underscore = first_underscore.or(Some(at));
            let longer = before.max(total.saturating_sub(before).saturating_sub(cells));
            if longer <= max && best.is_none_or(|(shortest, _)| longer < shortest) {
                best = Some((longer, at));
            }
        }
        at += grapheme.len();
        before = before.saturating_add(cells);
    }
    if let Some((_, at)) = best {
        return vec![line(name.get(..at).unwrap_or_default()), line(name.get(at + 1..).unwrap_or_default())];
    }
    // As far as the first line holds, between two graphemes.
    let (mut end, mut used) = (0, 0u64);
    for grapheme in text::graphemes(&name) {
        let cells = text::cells(grapheme);
        if used.saturating_add(cells) > max {
            break;
        }
        used += cells;
        end += grapheme.len();
    }
    if end == 0 {
        return vec![line(&name)];
    }
    // The underscore right after what holds, else the last one that it holds; never one that leaves a line empty.
    let underscore =
        if name.get(end..).is_some_and(|rest| rest.starts_with('_')) { Some(end) } else { name.get(..end).and_then(|head| head.rfind('_')) };
    let (first, second) = match (underscore.filter(|&at| at > 0 && at + 1 < name.len()), first_underscore) {
        (Some(at), _) => (name.get(..at), name.get(at + 1..)),
        // The first word does not hold: it keeps its line, cut, and the rest goes on the second (`appe… / csv`).
        (None, Some(at)) => (name.get(..at), name.get(at + 1..)),
        (None, None) if total <= max.saturating_mul(2) => {
            // Two even halves, the first the longer: the shortest first line of half the cells or more, within the line.
            let (mut middle, mut used) = (0, 0u64);
            for grapheme in text::graphemes(&name) {
                let cells = text::cells(grapheme);
                if used.saturating_add(cells) > max {
                    break;
                }
                used = used.saturating_add(cells);
                middle += grapheme.len();
                if used.saturating_mul(2) >= total {
                    break;
                }
            }
            if middle < name.len() { (name.get(..middle), name.get(middle..)) } else { (name.get(..end), name.get(end..)) }
        }
        (None, None) => (name.get(..end), name.get(end..)),
    };
    vec![line(first.unwrap_or_default()), line(second.unwrap_or_default())]
}

fn label_width(lines: &[Text]) -> i64 {
    lines.iter().map(|line| line.width).max().unwrap_or(0)
}

fn label_height(lines: &[Text]) -> i64 {
    line_height(label_size()).saturating_mul(lines.len() as i64)
}

/// Where the terminals of a compact block stand (notation 3.2, the defaults of N-15).
struct Places {
    /// The lines of the left and right sides, from the top, and the height of each.
    lines: Vec<Line>,
    ys: Vec<i64>,
    /// The height of the block: 8 above its first place, 8 below its last.
    height: i64,
}

/// The places of a compact block `width` wide and at least `least` high, a multiple of the grid: its lines from the top,
/// one per place, `node.pitch` apart, the first 8 below the top, the line of the `err` pair on the last place, so that a line has the same height on every
/// block whatever follows it. When they do not hold, the block grows by two places; every input stays on the left (the
/// top side comes with the `terminals` section, M1). A variadic call or an array has exactly one place per line.
fn places(node: &Node<'_>, least: i64) -> Places {
    let (grid, pitch) = (style::grid(), style::compact_pitch());
    let lines = lines(&node.inputs, &node.outputs);
    // A variadic call or an array: as tall as its lines, one place each, none empty, whatever `least` asks.
    let height = if node.per_value.is_some() { exact(lines.len()) } else { grown(lines.len(), least) };
    let error = |line: &Line| {
        line.0.and_then(|input| node.inputs.get(input)).is_some_and(|terminal| terminal.family.base == Base::Error && terminal.anchor())
            || line.1.and_then(|output| node.outputs.get(output)).is_some_and(|terminal| terminal.family.base == Base::Error)
    };
    let count = lines.len();
    let ys =
        lines.iter().enumerate().map(|(row, line)| if row + 1 == count && error(line) { height - grid } else { grid + row as i64 * pitch }).collect();
    Places { lines, ys, height }
}

/// The height of a compact node of exactly `count` places, one at least: 8 above the first, `node.pitch` between two, 8
/// below the last.
fn exact(count: usize) -> i64 {
    let (grid, pitch) = (style::grid(), style::compact_pitch());
    grid + (count.max(1) as i64 - 1).saturating_mul(pitch) + grid
}

/// The height of a compact node of `count` places, `least` at least: 8 above the first place and 8 below the last, `node.pitch`
/// between two, growing by two places at a time (notation 3.2).
fn grown(count: usize, least: i64) -> i64 {
    grown_to(exact(count), least)
}

/// The height of a compact node that `needed` must hold, `least` at least, growing by two places at a time (notation 3.2).
fn grown_to(needed: i64, least: i64) -> i64 {
    let pitch = style::compact_pitch();
    let mut height = least;
    while height < needed {
        height = up(height.saturating_add(2 * pitch));
    }
    height
}

/// Where the pills of the wires of each input stand (`Sized::reaches`).
pub type Reaches = Vec<Vec<(i64, i64)>>;

/// What the pills left of a block give: how far they reach left of it, where those of the wires stand (`Sized::reaches`),
/// and the box of the category of an error.
type PillsLeft = (i64, Reaches, Option<Area>);

/// The terminals of a block as drawn: how far its pills reach to the left, where each terminal is, and where each pill
/// of a wire stands (`Sized::reaches`).
struct AtPlaces {
    left: i64,
    inputs: Vec<(i64, i64)>,
    outputs: Vec<(i64, i64)>,
    reaches: Reaches,
    constants: Vec<Option<Area>>,
    category: Option<Area>,
}

/// The top of a block in `fill`, `height` high: rounded at the top with the block, square at the bottom.
fn rounded_top(fill: Colour, width: i64, height: i64, shapes: &mut Vec<Shape>) {
    let radius = style::radius();
    shapes.push(Shape::Rect { x: 0, y: 0, width, height, radius, paint: Paint::inks(Some(fill), None, 0) });
    let square = radius.min(height / 2);
    if square > 0 {
        shapes.push(Shape::Rect { x: 0, y: height - square, width, height: square, radius: 0, paint: Paint::inks(Some(fill), None, 0) });
    }
}

/// The body of a compact block (notation 3.2): its fill, the band of its library inside, at its top, its outline over
/// both. Where what the band leaves starts: 0 without a band.
fn body(inks: &Inks, band: Option<&Text>, (left, right): (i64, i64), width: i64, height: i64, shapes: &mut Vec<Shape>) -> i64 {
    let radius = style::radius();
    let outline = |paint| Shape::Rect { x: 0, y: 0, width, height, radius, paint };
    let Some(band) = band else {
        shapes.push(outline(inks.outlined(Some(inks.body))));
        return 0;
    };
    let band_height = style::band_height().min(height);
    shapes.push(outline(Paint::inks(Some(inks.body), None, 0)));
    rounded_top(inks.band, width, band_height, shapes);
    shapes.push(Shape::Poly {
        points: vec![(0, band_height), (width, band_height)],
        closed: false,
        paint: Paint::inks(None, Some(inks.stroke), style::outline()),
    });
    shapes.push(band.centred((left + width - right) / 2, band_height / 2, inks.band_text));
    shapes.push(outline(inks.outlined(None)));
    band_height
}

/// The body of a compact block whose function gives it an outline (spec 11.4): the outline filled, the band cut to it,
/// its divider across it, the outline stroked over both. Where what the band leaves starts: 0 without a band.
fn shaped(
    inks: &Inks,
    (drawn, index): &(Drawn, usize),
    band: Option<&Text>,
    (left, right): (i64, i64),
    width: i64,
    height: i64,
    shapes: &mut Vec<Shape>,
) -> i64 {
    let extent = drawn.points.iter().fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |(a, b, c, d), &(x, y)| (a.min(x), b.min(y), c.max(x), d.max(y)));
    let outline = |paint| Shape::Outline { x: 0, y: 0, outline: *index, extent, paint };
    let Some(band) = band else {
        shapes.push(outline(Paint::inks(Some(inks.body), Some(inks.stroke), style::outline())));
        return 0;
    };
    let band_height = style::band_height().min(height);
    shapes.push(outline(Paint::inks(Some(inks.body), None, 0)));
    let cut = above_line(&drawn.points, band_height);
    if cut.len() >= 3 {
        shapes.push(Shape::Poly { points: cut, closed: true, paint: Paint::inks(Some(inks.band), None, 0) });
    }
    let across = (crossing(drawn, BlockSide::Left, band_height), crossing(drawn, BlockSide::Right, band_height));
    if let (Some(from), Some(to)) = across {
        shapes.push(Shape::Poly { points: vec![from, to], closed: false, paint: Paint::inks(None, Some(inks.stroke), style::outline()) });
    }
    shapes.push(band.centred((left + width - right) / 2, band_height / 2, inks.band_text));
    shapes.push(outline(Paint::inks(None, Some(inks.stroke), style::outline())));
    band_height
}

/// What of a polygon lies above the line `y = limit`, closed (Sutherland and Hodgman, against one half-plane).
fn above_line(points: &[(i64, i64)], limit: i64) -> Vec<(i64, i64)> {
    let mut found = Vec::with_capacity(points.len());
    for (index, &a) in points.iter().enumerate() {
        let Some(&b) = points.get((index + 1) % points.len()) else { continue };
        let (a_in, b_in) = (a.1 <= limit, b.1 <= limit);
        if a_in {
            found.push(a);
        }
        if a_in != b_in && b.1 != a.1 {
            let x = a.0 + (b.0 - a.0) * (limit - a.1) / (b.1 - a.1);
            found.push((x, limit));
        }
    }
    found
}

/// The body of a compact block: its outline when it has one, else the block of notation 3.2.
fn body_of(
    inks: &Inks,
    drawn: Option<&(Drawn, usize)>,
    band: Option<&Text>,
    insets: (i64, i64),
    width: i64,
    height: i64,
    shapes: &mut Vec<Shape>,
) -> i64 {
    match drawn {
        Some(drawn) => shaped(inks, drawn, band, insets, width, height, shapes),
        None => body(inks, band, insets, width, height, shapes),
    }
}

/// The icon of a block (notation 3.2), in the middle of what its band leaves, as large as that room allows: its whole grid
/// scaled to fit the width of the block and its height under the band, the other side rounded down to a hundredth (#580);
/// the margin is the author's, in the grid of the icon (decided 2026-11-20). Left out when no room is left. Where it went:
/// its corner, its width and its height.
fn centred_icon((icon, (across, down)): ShownIcon, width: i64, height: i64, top: i64, shapes: &mut Vec<Shape>) -> Option<(i64, i64, i64, i64)> {
    let (room_width, room_height) = (i128::from(width), i128::from(height - top));
    let (across, down) = (i128::from(across), i128::from(down));
    // The room is wider than the grid, or as wide: the height fills it; otherwise the width does. A room or a grid of
    // nothing draws nothing.
    let drawn = if room_width * down >= room_height * across {
        (room_height * across).checked_div(down).map(|drawn| (drawn, room_height))
    } else {
        (room_width * down).checked_div(across).map(|drawn| (room_width, drawn))
    };
    if let Some((drawn_width, drawn_height)) = drawn
        && let (Ok(drawn_width), Ok(drawn_height)) = (i64::try_from(drawn_width), i64::try_from(drawn_height))
        && drawn_width > 0
        && drawn_height > 0
    {
        let centre = top + (height - top) / 2;
        let (x, y) = (width / 2 - drawn_width / 2, centre - drawn_height / 2);
        shapes.push(Shape::Icon { x, y, width: drawn_width, height: drawn_height, icon });
        return Some((x, y, drawn_width, drawn_height));
    }
    None
}

/// The items of an icon that lie in the bottom-right quarter of its grid, as `check` measures them, apart from the others:
/// the operation of a block of `queue` or `notifier`, and its channel (notation 3.2). With how far the first must rise for
/// its top to meet that of the others, in hundredths of a unit of the grid. None when either part is empty.
pub fn split_quarter(icon: &labcraft_graph::Icon, names: &Interner) -> Option<(labcraft_graph::Icon, labcraft_graph::Icon, i64)> {
    let (across, down) = labcraft_check::icon_grid(icon, names).ok()?;
    let (across, down) = (f64::from(across) / 2.0, f64::from(down) / 2.0);
    let boxed = |item: &labcraft_graph::IconItem| labcraft_check::icon_box(item, names);
    let (corner, rest): (Vec<_>, Vec<_>) =
        icon.items.iter().cloned().partition(|item| boxed(item).is_some_and(|((x, y), _)| x >= across && y >= down));
    let top = |items: &[labcraft_graph::IconItem]| items.iter().filter_map(|item| boxed(item).map(|((_, y), _)| y)).reduce(f64::min);
    let rise = ((top(&corner)? - top(&rest)?) * 100.0).round().max(0.0) as i64;
    let part = |items| labcraft_graph::Icon { items, ..icon.clone() };
    Some((part(rest), part(corner), rise))
}

/// An icon that a block shows: its index in `Drawing::icons`, and the width and the height of its grid (spec 11.1).
pub type ShownIcon = (usize, (u32, u32));

/// The icon that a block shows: whole, or, on a block of `queue.new` or `notifier.new` that writes its type, the rest of it
/// and its part of the bottom right, drawn in the top right: its index in `Drawing::icons`, and how far it rises, in
/// hundredths of a unit of the grid (notation 3.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockIcon {
    Whole(ShownIcon),
    Split { rest: ShownIcon, raised: (usize, i64) },
}

impl BlockIcon {
    /// The icon whole, for a block that draws no type: a split icon leaves it the name of the call.
    fn whole(self) -> Option<ShownIcon> {
        match self {
            BlockIcon::Whole(icon) => Some(icon),
            BlockIcon::Split { .. } => None,
        }
    }

    /// The icon drawn in the middle of the block: the whole, or the rest of it.
    fn centred(self) -> ShownIcon {
        match self {
            BlockIcon::Whole(icon) | BlockIcon::Split { rest: icon, .. } => icon,
        }
    }
}

/// The top of the line of the `▴` of `always`, centred 8 above the bottom of a compact node `height` high (notation 3.2).
fn always_top(height: i64) -> i64 {
    height - style::grid() - line_height(medium()) / 2
}

/// Where the `▴` of `always` goes on a block with terminals on its bottom side (notation 3.2, #254): over the place of
/// that side nearest the centre that holds none, the left one on a tie; at the centre 4 higher when each holds one.
/// Without a bottom side, at the centre. The `x` of its centre, and how far it rises.
pub(crate) fn always_place(places: &crate::block::Places, width: i64) -> (i64, i64) {
    if !places.has_side(BlockSide::Bottom) {
        return (width / 2, 0);
    }
    (1..=places.top)
        .filter(|&place| !places.inputs.iter().chain(&places.outputs).any(|&at| at == (BlockSide::Bottom, place)))
        .map(|place| places.at((BlockSide::Bottom, place)).0)
        .min_by_key(|x| ((x - width / 2).abs(), *x))
        .map_or((width / 2, 400), |x| (x, 0))
}

/// What stands outside an input of the top or the bottom side: the input, the `x` of its terminal, its family and what it
/// is, from the terminal outward.
type SidePill = (usize, i64, Family, Vec<Outside>);

/// Where the pills of the wires of each input of the top or the bottom side stand, by input: how far left of its terminal
/// each starts, and the height of its middle from the top of the block.
type SideReaches = Vec<(usize, Vec<(i64, i64)>)>;

/// The pills of the terminals of `side`, the top side or the bottom one of a block `height` high, by the `x` of their
/// terminal: each 8 from the edge above the block and 10 below it, under the mark of its terminal (a tag 16), one that would meet a neighbour stepping
/// away from the block, as each other pill of one terminal does, a constant and a tag with a line to their terminal; the pill
/// of a wire draws none, its wire comes through it (notation 2.7, 3.2, 3.3, #568). `alone`: the width of the block, when the
/// side has one terminal, whose pills are then centred on the block, moved just enough to stay about the lead. How far they
/// reach from the edge, how far left of the block, past its left edge, and right of its corner, and where each stands.
fn stack_pills(
    mut pills: Vec<SidePill>,
    (side, height): (BlockSide, i64),
    alone: Option<i64>,
    shapes: &mut Vec<Shape>,
    constants: &mut [Option<Area>],
) -> (i64, (i64, i64), SideReaches) {
    let (edge, towards, first) = if side == BlockSide::Top { (0, -1, style::grid()) } else { (height, 1, style::grid() + 200) };
    pills.sort_by_key(|(_, x, _, _)| *x);
    // The pills placed: where those of each terminal start and end across, and their far side from the edge.
    let mut placed: Vec<(i64, i64, i64)> = Vec::new();
    let (mut reach, mut left, mut right, mut at_places) = (0, 0, 0, Vec::new());
    for (input, x, family, outsides) in pills {
        // Those of this terminal, which end at one place across and stand on one another.
        let mut own: Option<(i64, i64, i64)> = None;
        let mut stands = Vec::new();
        for outside in &outsides {
            let (width_of, height) = (outside.width(), outside.height());
            // The right end of the pill on its terminal, its round end around the lead (notation 3.2): a neighbour on the
            // right steps away under it, past the leads that end on the pills before it.
            let farthest = x + height / 2 - width_of;
            let start = alone.map_or(farthest, |width| (width / 2 - width_of / 2).min(x - height / 2).max(farthest));
            let end = start + width_of;
            // The distance from the edge to the near side of the pill.
            let mut near = match (own, outside) {
                (Some((.., far)), _) => far + style::grid() / 2,
                (None, Outside::Tag(..)) => 2 * style::grid(),
                (None, _) => first,
            };
            for &(left_end, right_end, far) in &placed {
                if start < right_end + style::grid() && end + style::grid() > left_end {
                    near = near.max(far + style::grid() / 2);
                }
            }
            let at = |distance: i64| edge + towards * distance;
            let middle = at(near + height / 2);
            shapes.extend(outside.shapes(family, start, middle));
            shapes.extend(outside.lead(family, (x, at(near)), |short| (x, at(short))));
            match (outside, constants.get_mut(input)) {
                (Outside::Wire(_), _) => stands.push((x - start, middle)),
                (Outside::Constant(_) | Outside::Tag(..), Some(slot)) => *slot = Some((start, middle - height / 2, width_of, height)),
                _ => {}
            }
            reach = reach.max(near + height);
            left = left.max(-start);
            right = right.max(end);
            own = Some(own.map_or((start, end, near + height), |(from, to, _)| (from.min(start), to.max(end), near + height)));
        }
        placed.extend(own);
        at_places.push((input, stands));
    }
    (reach, (left, right), at_places)
}

/// Where the `after:` of a compact block that has none would stand (notation 2.7): at `after` when an outline moves it,
/// else on the top edge 8 from the left, as `compact_marks_at` places one.
fn latent_order(node: &Node<'_>, after: Option<(i64, i64)>) -> Option<(i64, i64)> {
    (!node.after).then(|| after.unwrap_or((style::grid(), 0)))
}

/// A compact block (a square or an oblong) from its terminals on their places (notation 3.2).
fn compact(width: i64, height: i64, shapes: Vec<Shape>, drawn: AtPlaces, order: Option<(i64, i64)>) -> Sized {
    Sized {
        left: drawn.left,
        right: style::terminal() / 2,
        inputs: drawn.inputs,
        outputs: drawn.outputs,
        order,
        reaches: drawn.reaches,
        constants: drawn.constants,
        category: drawn.category,
        ..Sized::new(width, height, shapes)
    }
}

/// The family of an error, whose colour the box of its category takes (notation 2.7, 4.3).
const ERROR: Family = Family { base: Base::Error, dimensions: 0 };

/// The box of the category of `errors.make` or `errors.raise_if` (notation 2.7): a list, in the colour of an error.
fn category_box(node: &Node<'_>) -> Option<ConstantBox> {
    match &node.kind {
        Kind::Call { category: Some((_, category)), .. } => Some(ConstantBox::category(category, ERROR)),
        _ => None,
    }
}

/// A pill placed beside the left or the right side of a block: its middle, half its height, where it starts and ends.
type PillBeside = (i64, i64, i64, i64);

/// Where a pill `width` wide, about `middle` and `half` high on each side of it, starts beside `side`, the left or the
/// right side of a block, from `start`: past each pill of `placed`, which go from the top down, that it would overlap,
/// stepping outward, its near end 8 beyond that pill (notation 3.2). Each move leaves one pill behind for good, so that a
/// pill moves at most once past each of the few that are less than a pill above it.
fn clear_of(placed: &[PillBeside], (middle, half): (i64, i64), width: i64, mut start: i64, side: BlockSide) -> i64 {
    let tallest = style::pill_height().max(style::constant_height());
    loop {
        let mut moved = false;
        for &(above, half_above, from, to) in placed.iter().rev() {
            if middle - above >= tallest {
                break;
            }
            if middle - above < half + half_above && start - style::grid() < to && start + width + style::grid() > from {
                start = if side == BlockSide::Left { from - style::grid() - width } else { to + style::grid() };
                moved = true;
            }
        }
        if !moved {
            return start;
        }
    }
}

/// Where what stands at one terminal starts, beside `side`, the left or the right side of a block, about the height `middle`: of
/// each of `sizes`, its width and half its height, from the terminal outward. The near end of the first is at `near`, that of
/// each other one 8 beyond the one before, and each is clear of the pills of `placed` ([`clear_of`]). They then stand there
/// as one pill, so that a terminal costs what stands at it, however many wires reach it.
pub(crate) fn beside(placed: &mut Vec<PillBeside>, middle: i64, near: i64, sizes: impl Iterator<Item = (i64, i64)>, side: BlockSide) -> Vec<i64> {
    let on_the_left = side == BlockSide::Left;
    let mut own: Option<(i64, i64, i64)> = None;
    let mut starts = Vec::new();
    for (width, half) in sizes {
        let near = own.map_or(near, |(_, from, to)| if on_the_left { from - style::grid() } else { to + style::grid() });
        let start = clear_of(placed, (middle, half), width, if on_the_left { near - width } else { near }, side);
        let end = start + width;
        own = Some(own.map_or((half, start, end), |(tall, from, to)| (tall.max(half), from.min(start), to.max(end))));
        starts.push(start);
    }
    placed.extend(own.map(|(half, from, to)| (middle, half, from, to)));
    starts
}

/// What stands outside an input, beside it.
enum Outside {
    /// An inline constant, or a hole, which the block draws with the line to its terminal (notation 2.7).
    Constant(ConstantBox),
    /// The pill of its wire (a field, a conversion), which the wire draws.
    Wire(Text),
    /// The tag of the element that the argument of an element parameter names, which the block draws with its wire
    /// (notation 3.1, spec 10.1), and whether the panel has none of that name (3.4).
    Tag(Text, bool),
}

impl Outside {
    /// What stands outside an input, from its terminal outward: its inline constant, which is the box of an array written
    /// there, or the tag of its element; then the pills of its wires (a field, a conversion), in the order of the text.
    fn of(terminal: &Terminal) -> Vec<Outside> {
        let nearest = match (ConstantBox::at(terminal), &terminal.seldom().element) {
            (Some(constant), _) => Some(Outside::Constant(constant)),
            (None, element) => {
                element.as_ref().map(|element| Outside::Tag(Text::new(element, label_line(), medium()), terminal.seldom().unknown_element))
            }
        };
        let pills = terminal.seldom().pills.iter().map(|pill| Outside::Wire(Text::new(pill, label_line(), medium())));
        nearest.into_iter().chain(pills).collect()
    }

    fn width(&self) -> i64 {
        match self {
            Outside::Constant(constant) => constant.width,
            Outside::Wire(text) => pill_width(text),
            Outside::Tag(text, _) => tag_width(text),
        }
    }

    /// Its width, and half its height.
    fn size(&self) -> (i64, i64) {
        (self.width(), self.height() / 2)
    }

    fn height(&self) -> i64 {
        match self {
            Outside::Constant(constant) => constant.height,
            Outside::Wire(_) | Outside::Tag(..) => style::pill_height(),
        }
    }

    /// How far from the edge of its terminal it stands on the left or the right side: 8, and a tag a little further, wired
    /// to it (notation 3.1, 3.2).
    fn gap(&self) -> i64 {
        if matches!(self, Outside::Tag(..)) { 2 * style::grid() } else { style::grid() }
    }

    /// What a block draws of it, from `x`: a constant, or a tag; the pill of a wire is the wire's.
    fn shapes(&self, family: Family, x: i64, middle: i64) -> Vec<Shape> {
        match self {
            Outside::Constant(constant) => constant.shapes(x, middle),
            Outside::Tag(text, unknown) => tag(text, family, x, middle, *unknown),
            Outside::Wire(_) => Vec::new(),
        }
    }

    /// The line from its edge, at `from`, to its terminal, whose point at a distance of its centre `to` gives; none for the
    /// pill of a wire, which has its wire.
    fn lead(&self, family: Family, from: (i64, i64), to: impl Fn(i64) -> (i64, i64)) -> Option<Shape> {
        match self {
            Outside::Constant(constant) => Some(constant.lead(from, to(constant::lead_end(family)))),
            Outside::Tag(..) => Some(tag_lead(family, from, to(style::terminal() / 2))),
            Outside::Wire(_) => None,
        }
    }
}

/// The mark of an element (notation 3.1, spec 10.1), centred on `(x, y)`, `side` wide: a square with a square inside, in
/// the colour of the family of the type of the element. *(proposed)*: the icon of the kind of the element, once the
/// panel draws the kinds.
pub fn element_mark(family: Family, x: i64, y: i64, side: i64) -> Vec<Shape> {
    let token = wire_token(family);
    let (half, inner) = (side / 2, side / 4);
    vec![
        Shape::Rect { x: x - half, y: y - half, width: side, height: side, radius: style::radius(), paint: Paint::both("node.fill", token, 120) },
        Shape::Rect { x: x - inner, y: y - inner, width: 2 * inner, height: 2 * inner, radius: 0, paint: Paint::fill(token) },
    ]
}

/// The side of the mark of an element in a tag.
const TAG_MARK: i64 = 800;

/// The tag of an element passed to a subfunction (notation 3.1, spec 10.1): a box with straight sides, never the round pill
/// of a value, its outline in the colour of the family of the type of the element, the mark of an element, then its name.
/// `unknown`: the panel has no element of that name (3.4).
pub fn tag(text: &Text, family: Family, x: i64, middle: i64, unknown: bool) -> Vec<Shape> {
    let (paint, ink) = if unknown {
        (Paint::both("pill.fill", HOLE_TOKEN, style::outline()).dashed(), HOLE_TOKEN)
    } else {
        (Paint::both("pill.fill", wire_token(family), style::outline()), "pill.text")
    };
    let mut shapes = vec![Shape::Rect {
        x,
        y: middle - style::pill_height() / 2,
        width: tag_width(text),
        height: style::pill_height(),
        radius: style::radius(),
        paint,
    }];
    let mark_x = x + style::padding() + TAG_MARK / 2;
    shapes.extend(element_mark(family, mark_x, middle, TAG_MARK));
    shapes.push(text.at(mark_x + TAG_MARK / 2 + style::padding(), middle, ink));
    shapes
}

pub fn tag_width(text: &Text) -> i64 {
    style::padding() + TAG_MARK + style::padding() + text.width + style::padding()
}

/// The wire from a tag to its terminal: thin, since it carries the element and not a value (notation 3.1).
fn tag_lead(family: Family, from: (i64, i64), to: (i64, i64)) -> Shape {
    Shape::Poly { points: vec![from, to], closed: false, paint: Paint::stroke(wire_token(family), style::outline()) }
}

/// The mark of direction of a terminal off its default side (notation 3.2): a chevron in `ink.muted`, centred on `(x, y)`,
/// pointing along `towards`, the way the data go.
fn chevron(x: i64, y: i64, towards: (i64, i64)) -> Shape {
    let (along, across) = (150, 250);
    let points = match towards {
        (dx, 0) => vec![(x - dx * along, y - across), (x + dx * along, y), (x - dx * along, y + across)],
        (_, dy) => vec![(x - across, y - dy * along), (x, y + dy * along), (x + across, y - dy * along)],
    };
    Shape::Poly { points, closed: false, paint: Paint::stroke("ink.muted", 150) }
}

/// A block, by the address of the section of its function, and the places of its terminals and its sides.
type OutlineKey = (usize, Vec<(BlockSide, u32)>, u32, u32);

pub struct Sizer {
    pub standard_everywhere: bool,
    /// `appearance.block_fill` is `neutral`: a header without a colour of its own stays without the fill of a band.
    pub neutral_blocks: bool,
    /// Every named constant with its name, as [`crate::ViewState::constant_names`] asks.
    pub constant_names: bool,
    /// An enlarged array whose elements do not all hold scrolls, as [`crate::ViewState::scrolling`] asks.
    pub scrolling: bool,
    /// The outlines drawn, by the block of their function and the places of their terminals: the calls of one function at
    /// one size share one, so that drawing them costs one outline, not one per call (spec 11.4).
    pub outlines: RefCell<HashMap<OutlineKey, Option<(Drawn, usize)>>>,
    /// The points of each outline drawn, by the index that `Shape::Outline` gives: what `Drawing::outlines` holds.
    pub outlines_drawn: RefCell<Vec<Vec<(i64, i64)>>>,
    /// The index of each outline drawn, by its points: two functions with one outline at one size, the D of `core.add` and
    /// of `core.lt`, share it.
    pub outline_index: RefCell<HashMap<Vec<(i64, i64)>, usize>>,
}

impl Sizer {
    pub fn new(standard_everywhere: bool) -> Sizer {
        Sizer {
            standard_everywhere,
            neutral_blocks: false,
            constant_names: false,
            scrolling: false,
            outlines: RefCell::new(HashMap::new()),
            outlines_drawn: RefCell::new(Vec::new()),
            outline_index: RefCell::new(HashMap::new()),
        }
    }
    /// The outlines drawn, which the drawing keeps: the caches that point into them go with them.
    pub fn take_outlines(&self) -> Vec<Vec<(i64, i64)>> {
        self.outlines.borrow_mut().clear();
        self.outline_index.borrow_mut().clear();
        self.outlines_drawn.take()
    }

    /// The node in its view: its band already chosen for the whole drawing (notation 3.2).
    /// `icon`: the icon of what it calls, when it shows one.
    pub fn size(&self, node: &Node<'_>, band: Option<&ShownText>, icon: Option<BlockIcon>) -> Sized {
        let standard = self.standard_everywhere || node.standard;
        let mut sized = match &node.kind {
            Kind::Constant { name, value, unnamed, enlarged, .. } => {
                let family = node.outputs.first().map_or(Family { base: Base::Unknown, dimensions: 0 }, |output| output.family);
                let boxed = enlarged
                    .as_ref()
                    .map_or_else(|| ConstantBox::whole(value, family), |enlarged| ConstantBox::enlarged(enlarged, family, self.scrolling));
                self.constant(
                    (!unnamed || self.constant_names).then_some(name.as_str()),
                    &boxed,
                    family,
                    node.outputs.first().is_some_and(|output| output.ignored),
                )
            }
            Kind::Call { qualified, short, block, .. } => {
                if standard {
                    self.standard(node, qualified, band.is_some())
                } else if let Some(block) = block {
                    self.sectioned(node, short, band, icon, block)
                } else {
                    self.square(node, short, band, icon.and_then(BlockIcon::whole), &Inks::known(node.unknown != Some(Unknown::Callee)))
                }
            }
            Kind::Construction { ty, .. } => {
                if standard {
                    self.standard(node, &format!("{ty} {{ }}"), band.is_some())
                } else {
                    self.oblong(node, vec![Text::new(ty, label_line(), label_size())], band)
                }
            }
            Kind::Variant { ty, variant, .. } => {
                if standard {
                    self.standard(node, &format!("{ty}.{variant}"), band.is_some())
                } else {
                    self.oblong(node, vec![Text::new(ty, label_line(), label_size()), Text::new(variant, label_line(), label_size())], band)
                }
            }
            Kind::Ui { operation, element, block, .. } => {
                if standard {
                    self.standard(node, &format!("ui.{operation} {element}"), false)
                } else {
                    let mut sized = match block {
                        Some(block) => self.sectioned(node, operation, None, icon, block),
                        None => self.square(node, operation, None, icon.and_then(BlockIcon::whole), &Inks::default()),
                    };
                    self.element_under(element, node.unknown == Some(Unknown::Part), &mut sized);
                    sized
                }
            }
            Kind::Structure(_) => Sized::new(0, 0, Vec::new()),
        };
        // A terminal that no line holds stays at the middle of the left or the right edge.
        sized.inputs.resize(node.inputs.len(), (0, sized.height / 2));
        sized.outputs.resize(node.outputs.len(), (sized.width, sized.height / 2));
        if let Some(label) = &node.label {
            // Above the block, whose band is inside it (notation 3.1, 3.2).
            // Right of an `after:` terminal on the top edge, which a wire reaches from above (notation 2.2).
            let text = Text::new(&format!("{label}:"), any_text(), medium());
            // A block with a top side draws it 4 below, clear of the wires that come down to that side, and under the
            // lanes of its bottom side if it has one (notation 3.2, #254).
            let room = 400 + line_height(medium());
            let (start, middle) = if sized.top_side {
                let middle = sized.height + sized.below + 400 + line_height(medium()) / 2;
                sized.below += room;
                (0, middle)
            } else {
                let start = match sized.order {
                    Some((x, _)) if x > 0 => x + style::terminal() / 2 + style::padding(),
                    _ => 0,
                };
                let middle = -sized.above - 400 - line_height(medium()) / 2;
                sized.above += room;
                (start, middle)
            };
            sized.shapes.push(text.at(start, middle, "ink.muted"));
            sized.right = sized.right.max(start + text.width - sized.width);
            sized.label_end = Some((start + text.width + style::padding(), middle));
            sized.label = Some((start, middle - line_height(medium()) / 2, text.width, line_height(medium())));
        }
        if let (Some(names), Some((x, y))) = (&node.unknown_after, sized.order) {
            self.unknown_order(names, (x, y), &mut sized);
        }
        sized
    }

    /// The name of the element of a node of `ui`, centred under its block, in small text (notation 3.2), as an obstacle that
    /// the wires go round: the tooltip has it whole. `unknown`: the panel has no element of that name (3.4).
    fn element_under(&self, element: &str, unknown: bool, sized: &mut Sized) {
        if element.is_empty() {
            return;
        }
        let text = Text::new(element, element_cells(), small());
        let (line, around) = (line_height(small()), if unknown { AROUND_A_NAME } else { 0 });
        let (x, top) = (sized.width / 2 - text.width / 2, sized.height + UNDER_A_BLOCK);
        if unknown {
            sized.shapes.extend(unknown_name(&text, x, top + line / 2, Detail::Label));
        } else {
            sized.shapes.push(text.at(x, top + line / 2, "ink.muted"));
        }
        sized.caption = Some((x - around, top, text.width + 2 * around, line));
        sized.left = sized.left.max(around - x);
        sized.right = sized.right.max(x + text.width + around - sized.width);
        // To the grid, as what every block reserves below (notation 2.2).
        sized.below = sized.below.max(up(UNDER_A_BLOCK + line));
    }

    /// What the `after:` at `(x, y)` waits on that `check` does not know (notation 3.4): a pill left of the block and above it,
    /// where no wire of the block and no label is, its line going to the terminal as an order wire does, from above.
    fn unknown_order(&self, names: &str, (x, y): (i64, i64), sized: &mut Sized) {
        let boxed = ConstantBox::of(&Constant::unknown(names.to_owned()), Family::ORDER);
        // Past the pills of a top side, which can reach left of the block.
        let base = if sized.top_side { sized.above } else { 0 };
        let middle = -base - style::grid() - boxed.height / 2;
        let end = x - style::grid();
        sized.shapes.extend(boxed.shapes(end - boxed.width, middle));
        let points = vec![(end, middle), (x, middle), (x, y - style::terminal() / 2)];
        sized.shapes.push(Shape::Poly { points, closed: false, paint: Paint::stroke(HOLE_TOKEN, style::width_data()) });
        sized.waits_on = Some(boxed.area(end - boxed.width, middle));
        sized.above = sized.above.max(base + style::grid() + boxed.height);
        sized.left = sized.left.max(boxed.width - end);
    }

    /// A named constant, or a construction folded: its name, unless nobody chose it, its box, and its output, joined to it by
    /// a line (notation 2.7, 3.1). Enlarged, its name and its output are level with its first line.
    fn constant(&self, name: Option<&str>, boxed: &ConstantBox, family: Family, ignored: bool) -> Sized {
        let height = constant::NODE_HEIGHT.max(boxed.height);
        // Its first line, enlarged; otherwise its middle, which a box taller than 16 (`node.constant_height`) moves down.
        let middle = if boxed.has_lines() { constant::NODE_HEIGHT / 2 } else { height / 2 };
        let mut shapes = Vec::new();
        let (mut x, mut named) = (0, None);
        if let Some(name) = name {
            let name = Text::new(name, any_text(), large());
            shapes.push(name.at(0, middle, "node.title"));
            named = Some((0, middle - line_height(large()) / 2, name.width, line_height(large())));
            x = name.width + style::grid();
        }
        shapes.extend(boxed.shapes(x, middle));
        let end = x + boxed.width;
        let width = end + style::grid();
        shapes.push(boxed.lead((end, middle), (width - style::terminal() / 2, middle)));
        shapes.extend(terminal(family, width, middle, 100, ignored));
        let value = Some((x, boxed.top(middle), boxed.width, boxed.height));
        let rows = boxed.rows(x, middle);
        Sized { right: style::terminal() / 2, outputs: vec![(width, middle)], value, name: named, rows, ..Sized::new(width, height, shapes) }
    }

    /// The pills left of the inputs of a node, outside (notation 3.2): its inline constants, which it draws, each with a
    /// line to its terminal, and the pills of the wires that reach it, which the wires draw; and the category of an error
    /// at `category`, the height of a place that no terminal takes, its line to the edge (2.7). A pill that would overlap
    /// a pill above it, or another one of its terminal, steps outward, past it. How far the pills reach left of the block,
    /// where those of the wires stand, and the box of the category.
    fn outside_pills(
        &self,
        node: &Node<'_>,
        at: &[(usize, i64, i64)],
        category: Option<i64>,
        shapes: &mut Vec<Shape>,
        constants: &mut [Option<Area>],
    ) -> PillsLeft {
        let mut left = style::terminal() / 2;
        let mut reaches = vec![Vec::new(); node.inputs.len()];
        let mut category_at = None;
        // Each input by its index, the category without one.
        let mut order: Vec<(Option<usize>, i64, i64)> = at.iter().map(|&(input, x, y)| (Some(input), x, y)).collect();
        let category = category.zip(category_box(node));
        if let Some((y, _)) = category {
            order.push((None, 0, y));
        }
        order.sort_by_key(|&(_, _, y)| y);
        let mut placed: Vec<PillBeside> = Vec::new();
        for (input, x, y) in order {
            let (outsides, family) = match input {
                Some(input) => {
                    let Some(terminal_of) = node.inputs.get(input) else { continue };
                    (Outside::of(terminal_of), terminal_of.family)
                }
                None => {
                    let Some((_, boxed)) = &category else { continue };
                    (vec![Outside::Constant(boxed.clone())], ERROR)
                }
            };
            let Some(nearest) = outsides.first() else { continue };
            let near = x - style::terminal() / 2 - nearest.gap();
            let starts = beside(&mut placed, y, near, outsides.iter().map(Outside::size), BlockSide::Left);
            for (outside, &start) in outsides.iter().zip(&starts) {
                let (width, half) = outside.size();
                let end = start + width;
                left = left.max(-start);
                shapes.extend(outside.shapes(family, start, y));
                let Some(input) = input else {
                    // No terminal: its line goes to the edge.
                    shapes.extend(outside.lead(family, (end, y), |_| (x, y)));
                    category_at = Some((start, y - half, width, 2 * half));
                    continue;
                };
                shapes.extend(outside.lead(family, (end, y), |short| (x - short, y)));
                match (outside, reaches.get_mut(input), constants.get_mut(input)) {
                    (Outside::Wire(_), Some(pills), _) => pills.push((x - start, 0)),
                    (Outside::Constant(_) | Outside::Tag(..), _, Some(slot)) => *slot = Some((start, y - half, width, 2 * half)),
                    _ => {}
                }
            }
        }
        (left, reaches, category_at)
    }

    /// A compact block (notation 3.2): `node.square` wide, as tall as its places need and at least as tall as wide, the
    /// icon or the name in its centre. Neither the name nor the band makes it larger.
    fn square(&self, node: &Node<'_>, short: &str, band: Option<&ShownText>, icon: Option<ShownIcon>, inks: &Inks) -> Sized {
        let width = block_width();
        let places = places(node, style::square());
        let side = places.height;
        // The name of a node `always` on one line, between the band and its `▴`, which it never meets.
        let label = match icon {
            Some(_) => Vec::new(),
            None if node.always => vec![Text::new(short, name_cells(), label_size())],
            None => label_lines(short, name_cells()),
        };
        let band = band.map(|band| Text::measured(band.clone(), small()));
        let mut shapes = Vec::new();
        // A block too low for its band, lower than twice its height (a variadic call of one or two values, notation 3.2),
        // draws it above, on the block, without moving it, as a block that its section places does (#419).
        let band_height = style::band_height();
        let above = band.as_ref().filter(|_| side < 2 * band_height);
        if let Some(text) = above {
            let radius = style::radius();
            shapes.push(Shape::Rect {
                x: 0,
                y: -band_height,
                width,
                height: band_height + radius,
                radius,
                paint: Paint::inks(Some(inks.band), Some(inks.stroke), style::outline()),
            });
            shapes.push(text.centred(width / 2, -band_height / 2, inks.band_text));
        }
        let inside = if above.is_some() { None } else { band.as_ref() };
        let top = body(inks, inside, band_insets(node), width, side, &mut shapes);
        // In the centre of what the band leaves.
        let centre = top + (side - top) / 2;
        match icon {
            Some(icon) => {
                centred_icon(icon, width, side, top, &mut shapes);
            }
            None => {
                let height = line_height(label_size());
                let centre = if node.always { (top + always_top(side)) / 2 } else { centre };
                let top = centre - height * label.len() as i64 / 2;
                for (row, line) in label.iter().enumerate() {
                    shapes.push(line.centred(width / 2, top + height * row as i64 + height / 2, inks.ink));
                }
            }
        }
        let drawn = self.terminals(node, &places, width, &mut shapes);
        let order = self.compact_marks(node, width, side, inks.ink, &mut shapes);
        let raised = if above.is_some() { band_height } else { 0 };
        Sized { above: raised, coarse: inks.coarse(), latent_order: latent_order(node, None), ..compact(width, side, shapes, drawn, order) }
    }

    /// A compact block whose function places its terminals (spec 11.2, notation 3.2): as large as its places, each
    /// terminal on its own, a mark of direction on one off its default side, the band inside or above, the label below
    /// when the top side holds a terminal.
    /// A primitive of `core` is one, from its file of `libs/core` (spec A.1): its glyph in the centre, and `with_unit` and
    /// `unitless` as wide as their unit, whose width no section gives.
    fn sectioned(&self, node: &Node<'_>, short: &str, band: Option<&ShownText>, icon: Option<BlockIcon>, block: &Block) -> Sized {
        let mut places = crate::block::places(block, node);
        if places.inputs.len() != node.inputs.len() || places.outputs.len() != node.outputs.len() {
            // The block of 40, in the colours of its file all the same: its icon was drawn in their ink.
            return self.square(node, short, band, icon.and_then(BlockIcon::whole), &Inks::of(&block.colours));
        }
        let glyph = match &node.kind {
            Kind::Call { glyph, .. } => glyph.as_ref(),
            _ => None,
        };
        // A channel that writes its type keeps its block of 40 (notation 3.2).
        if let Some(Glyph::Unit(unit)) = glyph.filter(|_| !matches!(icon, Some(BlockIcon::Split { .. }))) {
            // `with_unit` and `unitless`: as wide as their unit and 3 on each side, in whole places (spec 11.2); a sign
            // keeps the width of the section.
            let text = Text::new(unit, any_text(), large());
            // One that is not known has a box, which the cut corners leave its room.
            let around = if node.unknown == Some(Unknown::Part) { 600 + 2 * style::chamfer() } else { 600 };
            let wide = (text.width + around + crate::block::PITCH - 1) / crate::block::PITCH - 1;
            places.top = places.top.max(u32::try_from(wide).unwrap_or(u32::MAX));
        }
        // A sign is drawn by the icon of its file (spec A.1), and stays a text only without one; a unit is a text.
        let glyph = glyph.and_then(|glyph| match glyph {
            Glyph::Sign(_) if icon.is_some() => None,
            Glyph::Sign(sign) => Some(Text::new(sign, any_text(), large())),
            Glyph::Unit(unit) => Some(Text::new(unit, any_text(), large())),
        });
        let (width, height) = (places.width(), places.height());
        let inks = Inks::of(&block.colours);
        let top_side = places.has_side(BlockSide::Top);
        // Where the `▴` of `always` goes, which the name keeps clear of, raised or not (#254).
        let always = always_place(&places, width);
        // Its outline at the size of this call: the ordinary block where a guard breaks there (11.4), which `check` says.
        let drawn = block.outline.as_ref().and_then(|read| {
            let key = (std::ptr::from_ref(block) as usize, places.inputs.iter().chain(&places.outputs).copied().collect(), places.top, places.left);
            if let Some(found) = self.outlines.borrow().get(&key) {
                return found.clone();
            }
            let variadic = match &node.per_value {
                Some(PerValue::Param(name)) => Some(name.as_str()),
                _ => None,
            };
            let frame = Frame::of(&places, &node.inputs, &node.outputs, variadic, style::chamfer());
            let found = draw(read, &frame).ok().flatten().map(|drawn| {
                let mut list = self.outlines_drawn.borrow_mut();
                let index = *self.outline_index.borrow_mut().entry(drawn.points.clone()).or_insert_with(|| {
                    list.push(drawn.points.clone());
                    list.len() - 1
                });
                (drawn, index)
            });
            self.outlines.borrow_mut().insert(key, found.clone());
            found
        });
        let start = |index: usize| drawn.as_ref().and_then(|(drawn, _)| drawn.starts.get(index).copied());
        // The band was cut to a block of 40 (`band_room`): a block that the section makes narrower cuts it to its own width.
        let band = band.map(|band| {
            let text = Text::measured(band.clone(), small());
            let cells = band_cells(width, band_insets(node));
            if text.shown.cells > cells { Text::new(&text.shown.text(), cells, small()) } else { text }
        });
        let mut shapes = Vec::new();
        let mut above = 0;
        // A block too low for its band, lower than twice its height, draws a band `inside` above, unless a top side keeps
        // it inside (notation 3.2).
        let place = match block.band.unwrap_or(BandPlace::Inside) {
            BandPlace::Inside if height < 2 * style::band_height() && !top_side => BandPlace::Above,
            place => place,
        };
        let top = match (band, place) {
            (None, _) | (Some(_), BandPlace::Hidden) => body_of(&inks, drawn.as_ref(), None, (0, 0), width, height, &mut shapes),
            // On the block, 12 high, without moving it: its corner, its size and its lines stay.
            (Some(text), BandPlace::Above) if !top_side => {
                let band_height = style::band_height();
                let radius = style::radius();
                shapes.push(Shape::Rect {
                    x: 0,
                    y: -band_height,
                    width,
                    height: band_height + radius,
                    radius,
                    paint: Paint::inks(Some(inks.band), Some(inks.stroke), style::outline()),
                });
                shapes.push(text.centred(width / 2, -band_height / 2, inks.band_text));
                above = band_height;
                body_of(&inks, drawn.as_ref(), None, (0, 0), width, height, &mut shapes)
            }
            (Some(text), _) if top_side => {
                // In the widest gap between the terminals of the top side, cut to it.
                let mut xs: Vec<i64> =
                    places.inputs.iter().chain(&places.outputs).filter(|at| at.0 == BlockSide::Top).map(|at| places.at(*at).0).collect();
                if node.after {
                    xs.push(style::grid());
                }
                xs.push(0);
                xs.push(width);
                xs.sort_unstable();
                let reach = style::terminal() / 2 + 200;
                let (from, to) =
                    xs.windows(2).filter_map(|pair| pair.first().zip(pair.get(1))).map(|(a, b)| (*a, *b)).fold((0, 0), |best, (a, b)| {
                        let (a, b) = (if a > 0 { a + reach } else { a + 200 }, if b < width { b - reach } else { b - 200 });
                        if b - a > best.1 - best.0 { (a, b) } else { best }
                    });
                let cells = cells_in(to - from, small());
                let cut = if cells == 0 { Text::new("", 1, small()) } else { Text::new(&text.shown.text(), cells, small()) };
                body_of(&inks, drawn.as_ref(), Some(&cut), (from, width - to), width, height, &mut shapes)
            }
            (Some(text), _) => body_of(&inks, drawn.as_ref(), Some(&text), band_insets(node), width, height, &mut shapes),
        };
        // The centre: the icon, scaled to fit what the band leaves (#580); else the name, cut to the width.
        let centre = top + (height - top) / 2;
        let face = |text: &Text, middle: i64| match node.unknown {
            // The box takes what the block leaves around the name, which is cut no shorter for it.
            Some(_) => {
                let left = (width - text.width) / 2;
                boxed_name(text, left, middle, (left - 100).clamp(0, AROUND_A_NAME), Detail::Label)
            }
            None => vec![text.centred(width / 2, middle, inks.ink)],
        };
        match (glyph, icon) {
            // A channel that writes its type (notation 3.2): its icon, the part of its bottom right raised to the top of
            // the rest, and the type on the line of the third place, which neither file gives a terminal, clear of the `err` of
            // the fourth: in small text, cut to the block less 1 on each side.
            (Some(text), Some(BlockIcon::Split { rest: icon @ (_, (_, down)), raised: (raised, rise) })) => {
                if let Some((x, y, drawn_width, drawn_height)) = centred_icon(icon, width, height, top, &mut shapes) {
                    let up = (i128::from(drawn_height) * i128::from(rise))
                        .checked_div(i128::from(down) * 100)
                        .and_then(|up| i64::try_from(up).ok())
                        .unwrap_or(0);
                    shapes.push(Shape::Icon { x, y: y - up, width: drawn_width, height: drawn_height, icon: raised });
                }
                let below = Text::new(&text.shown.text(), cells_in(width - 200, small()), small());
                shapes.extend(face(&below, 3 * crate::block::PITCH));
            }
            // The glyph of a primitive that is a text (notation 3.2).
            (Some(text), _) => shapes.extend(face(&text, centre)),
            (None, Some(icon)) => {
                centred_icon(icon.centred(), width, height, top, &mut shapes);
            }
            (None, None) => {
                let cells = cells_in(width - style::terminal(), label_size());
                let line = line_height(label_size());
                // As many lines as what the band leaves holds: two cut on one, or none in a block too low (notation 3.2).
                let rows = (height - top) / line;
                // A `▴` raised over a full bottom side leaves the name only the room above it, which it never meets (#254).
                let crowded = node.always && always.1 > 0 && always_top(height) - always.1 - top < line;
                let label = if rows <= 0 || cells == 0 || crowded {
                    Vec::new()
                } else if node.always || rows == 1 {
                    vec![Text::new(short, cells, label_size())]
                } else {
                    label_lines(short, cells)
                };
                let centre = if node.always { (top + always_top(height) - always.1) / 2 } else { centre };
                let first = centre - line * label.len() as i64 / 2;
                for (row, text) in label.iter().enumerate() {
                    shapes.push(text.centred(width / 2, first + line * row as i64 + line / 2, inks.ink));
                }
            }
        }
        // The terminals, the pills of their constants, and a mark of direction on those off their default side.
        let half = style::terminal() / 2;
        let mut pills = Vec::new();
        let (mut right, mut over) = (half, above);
        let mut inputs = Vec::with_capacity(node.inputs.len());
        let mut constants = vec![None; node.inputs.len()];
        let mut tops: Vec<SidePill> = Vec::new();
        let mut bottoms: Vec<SidePill> = Vec::new();
        let mut rights = Vec::new();
        for (index, (terminal_of, at)) in node.inputs.iter().zip(&places.inputs).enumerate() {
            let (x, y) = start(index).unwrap_or_else(|| places.at(*at));
            shapes.extend(terminal_on(at.0, true, terminal_of.family, (x, y), false));
            inputs.push((x, y));
            match at.0 {
                BlockSide::Left => pills.push((index, x, y)),
                BlockSide::Right => {
                    shapes.push(chevron(x + half + 400, y, (-1, 0)));
                    rights.push((index, x, y));
                }
                BlockSide::Top => tops.push((index, x, terminal_of.family, Outside::of(terminal_of))),
                // Off its default side: a mark that points up into the block, then the pill below it.
                BlockSide::Bottom => {
                    shapes.push(chevron(x, y + half + 400, (0, -1)));
                    bottoms.push((index, x, terminal_of.family, Outside::of(terminal_of)));
                }
            }
        }
        // Above a terminal of the top side, its bottom 8 above the edge; below one of the bottom side, its top 10 below
        // the edge, under its mark (notation 3.2, #254).
        // A side of one terminal has its pill in its middle; the `after:` terminal is one of the top side.
        let alone = |side: BlockSide| {
            let count = places.inputs.iter().chain(&places.outputs).filter(|(of, _)| *of == side).count();
            (count + usize::from(side == BlockSide::Top && node.after) == 1).then_some(width)
        };
        let (over_pills, across_tops, mut on_sides) = stack_pills(tops, (BlockSide::Top, height), alone(BlockSide::Top), &mut shapes, &mut constants);
        over = over.max(over_pills);
        // What the pills reserve below, to the grid: a node placed above another one rests on it by `below`, and stays on
        // the grid of its frame only if that is (notation 2.2); two pills stepped down reach 42.
        let (under, across_bottoms, below_pills) =
            stack_pills(bottoms, (BlockSide::Bottom, height), alone(BlockSide::Bottom), &mut shapes, &mut constants);
        on_sides.extend(below_pills);
        let mut outputs = Vec::with_capacity(node.outputs.len());
        for (index, (output, at)) in node.outputs.iter().zip(&places.outputs).enumerate() {
            let (x, y) = start(node.inputs.len() + index).unwrap_or_else(|| places.at(*at));
            shapes.extend(terminal_on(at.0, false, output.family, (x, y), output.ignored));
            match at.0 {
                BlockSide::Left => shapes.push(chevron(x - half - 400, y, (-1, 0))),
                BlockSide::Top => shapes.push(chevron(x, y - half - 400, (0, -1))),
                // Down is the way of a vertical flow: no mark (notation 3.2, #254).
                BlockSide::Right | BlockSide::Bottom => {}
            }
            outputs.push((x, y));
        }
        // The category of an error, on the first place of the left side that no terminal takes, which `block::places` keeps
        // for it: within the height of the block, which nothing below it reserves.
        let category = crate::block::free_on_the_left(&places).map(|place| places.at((BlockSide::Left, place)).1);
        let (left, mut reaches, category) = self.outside_pills(node, &pills, category, &mut shapes, &mut constants);
        // The pills of the top and the bottom side can reach past the left and the right edge too. Where each stands, for the
        // pill of a wire, which its wire draws (#568).
        let left = left.max(across_tops.0).max(across_bottoms.0);
        right = right.max(across_tops.1.max(across_bottoms.1) - width);
        for (input, stands) in on_sides {
            if let (Some(pills), Some(&(_, y))) = (reaches.get_mut(input), inputs.get(input)) {
                *pills = stands.into_iter().map(|(reach, middle)| (reach, middle - y)).collect();
            }
        }
        // On the right side, the mirror of the left one (notation 3.2): its constants, its tags and the pills of its wires,
        // each 8 right of its terminal, a tag 16, from the top down, stepping outward past a pill above that it would
        // overlap and past another one of its terminal (#680, #719); a wire comes down past them (below).
        rights.sort_by_key(|&(_, _, y)| y);
        let mut placed: Vec<PillBeside> = Vec::new();
        for (input, x, y) in rights {
            let Some(terminal_of) = node.inputs.get(input) else { continue };
            let outsides = Outside::of(terminal_of);
            let Some(nearest) = outsides.first() else { continue };
            let starts = beside(&mut placed, y, x + half + nearest.gap(), outsides.iter().map(Outside::size), BlockSide::Right);
            for (outside, &start) in outsides.iter().zip(&starts) {
                let (width_of, half_of) = outside.size();
                right = right.max(start + width_of - width);
                shapes.extend(outside.shapes(terminal_of.family, start, y));
                // To the point of the terminal of an error on that side, not to its notch.
                let reach = |short: i64| (x + short.max(half), y);
                shapes.extend(outside.lead(terminal_of.family, (start, y), reach));
                match (outside, reaches.get_mut(input), constants.get_mut(input)) {
                    // The pill of its wire, on its last horizontal, which the wire draws.
                    (Outside::Wire(_), Some(pills), _) => pills.push((x - start, 0)),
                    (Outside::Constant(_) | Outside::Tag(..), _, Some(slot)) => *slot = Some((start, y - half_of, width_of, 2 * half_of)),
                    _ => {}
                }
            }
        }
        // The `after:` terminal starts where the outline crosses its place, wherever that is (11.4).
        let after = drawn.as_ref().and_then(|(drawn, _)| crossing(drawn, BlockSide::Top, style::grid()));
        let order = self.compact_marks_at(node, height, after, always, inks.ink, &mut shapes);
        let latent_order = latent_order(node, after);
        // A lane above the block for each wire of a terminal off its default side, the outputs first, then the inputs;
        // below it for the bottom side, counted up from the bottom of what the node reserves there.
        let (mut lane, mut lane_below, mut beside_left, mut beside_right) = (0_i64, 0_i64, 0_i64, 0_i64);
        let gap = style::wire_gap();
        // Beside a side, each wire one gap further out than the one before, and past the pills of the right side that it
        // passes on its way down to its terminal, its own included, constants and tags too, by 8 at least (#680, #719).
        let mut take = |side: BlockSide, default: BlockSide, least: i64| {
            (side != default).then(|| {
                let counter = if side == BlockSide::Bottom { &mut lane_below } else { &mut lane };
                *counter += 1;
                let offset = (*counter - 1) * gap;
                let beside = match side {
                    BlockSide::Left => &mut beside_left,
                    BlockSide::Right => &mut beside_right,
                    BlockSide::Top | BlockSide::Bottom => return (side, offset, 0),
                };
                *beside = (*beside + gap).max(least);
                (side, offset, *beside)
            })
        };
        let lanes_out: Vec<Option<Lane>> = places.outputs.iter().map(|at| take(at.0, BlockSide::Right, 0)).collect();
        let lanes_in: Vec<Option<Lane>> = places
            .inputs
            .iter()
            .zip(&inputs)
            .zip(&node.inputs)
            .map(|((at, &(x, y)), terminal_of)| {
                // Its own pills too, and the box of an array written there whose elements read wires; another constant has none.
                let wired = terminal_of.constant.is_none() || !terminal_of.seldom().pills.is_empty() || !terminal_of.seldom().in_parts.is_empty();
                let past = (at.0 == BlockSide::Right && wired)
                    .then(|| placed.iter().filter(|&&(other, ..)| other <= y).map(|&(.., end)| end - x + style::grid()).max())
                    .flatten();
                take(at.0, BlockSide::Left, past.unwrap_or(0))
            })
            .collect();
        let over = over + lane * gap;
        let (reach_left, reach_right, reach_top, reach_bottom) =
            drawn.as_ref().map_or((0, 0, 0, 0), |(drawn, _)| (drawn.left, drawn.right, drawn.top, drawn.bottom));
        let (left, right, over) = (left.max(reach_left + half), right.max(reach_right + half), over.max(reach_top));
        // The lanes below run under the pills of the bottom side and the outline.
        // To the grid: a node placed above another one rests on it by `below`, and stays on the grid of its frame only if
        // that is (notation 2.2); two pills stepped down reach 42.
        let below = under.max(reach_bottom) + lane_below * gap;
        let below = (below + style::grid() - 1).div_euclid(style::grid()) * style::grid();
        Sized {
            latent_order,
            coarse: inks.coarse(),
            lanes: (lanes_in, lanes_out),
            held: places.held.clone(),
            reach: (reach_left, reach_right, reach_top, reach_bottom),
            // The wires that run up beside a side, and the chevrons, reach out that far.
            left: left.max(if beside_left > 0 { half + beside_left } else { 0 }),
            right: right.max(if beside_right > 0 { half + beside_right } else { 0 }),
            above: over,
            below,
            lanes_below: below,
            top_side,
            inputs,
            outputs,
            order,
            reaches,
            constants,
            category,
            ..Sized::new(width, height, shapes)
        }
    }

    /// The terminals of a block on its places, and the pills of its constants.
    fn terminals(&self, node: &Node<'_>, places: &Places, width: i64, shapes: &mut Vec<Shape>) -> AtPlaces {
        let mut pills = Vec::new();
        let mut inputs = vec![(0, 0); node.inputs.len()];
        let mut outputs = vec![(width, 0); node.outputs.len()];
        for (line, &y) in places.lines.iter().zip(&places.ys) {
            if let Some(input) = line.0.and_then(|index| node.inputs.get(index).map(|terminal| (index, terminal))) {
                shapes.extend(terminal(input.1.family, 0, y, 100, false));
                pills.push((input.0, 0, y));
                if let Some(at) = inputs.get_mut(input.0) {
                    *at = (0, y);
                }
            }
            if let Some((index, output)) = line.1.and_then(|index| node.outputs.get(index).map(|output| (index, output))) {
                shapes.extend(terminal(output.family, width, y, 100, output.ignored));
                if let Some(at) = outputs.get_mut(index) {
                    *at = (width, y);
                }
            }
        }
        let mut constants = vec![None; node.inputs.len()];
        // The category of an error, on the first place without an input, else on the first, past the pill there: within
        // the height of the block, which nothing below it reserves.
        let pitch = style::compact_pitch();
        let category = (0..)
            .map(|row| style::grid() + row * pitch)
            .find(|y| pills.iter().all(|&(_, _, taken)| taken != *y))
            .filter(|&y| y <= places.height - style::grid())
            .or(Some(style::grid()));
        let (left, reaches, category) = self.outside_pills(node, &pills, category, shapes, &mut constants);
        AtPlaces { left, inputs, outputs, reaches, constants, category }
    }

    /// What the compact view never hides (notation 3.2): `always` as `▴` at the bottom, in the ink of the body, the
    /// `after:` terminal, whose centre it gives.
    fn compact_marks(&self, node: &Node<'_>, width: i64, height: i64, ink: Token, shapes: &mut Vec<Shape>) -> Option<(i64, i64)> {
        self.compact_marks_at(node, height, None, (width / 2, 0), ink, shapes)
    }

    /// The same, the `after:` terminal at `after` when an outline moves it, else on the top edge 8 from the left, and the
    /// `▴` centred on `always_x`, `lift` higher.
    fn compact_marks_at(
        &self,
        node: &Node<'_>,
        height: i64,
        after: Option<(i64, i64)>,
        (always_x, lift): (i64, i64),
        ink: Token,
        shapes: &mut Vec<Shape>,
    ) -> Option<(i64, i64)> {
        // The icons of `time` write the name of the function where the `▴` goes, and these only read the clock (notation 3.2).
        let names_itself = matches!(&node.kind, Kind::Call { primitive: Some(PrimitiveLibrary::Time), .. });
        if node.always && !names_itself {
            let mark = Text::new("\u{25B4}", 1, medium());
            shapes.push(mark.centred(always_x, always_top(height) + line_height(medium()) / 2 - lift, ink));
        }
        if !node.after {
            return None;
        }
        let (x, y) = after.unwrap_or((style::grid(), 0));
        // On the top edge, its wire coming down to it: turned a quarter, its chevron points down into the block, as every
        // input of the top side does (notation 3.2, 4.1; #691).
        shapes.extend(turned(vec![order_terminal(x, y)], x, y, true));
        Some((x, y))
    }

    /// A construction or a variant constructor: as wide as its label, never a square (notation 3.2). Its band, cut to its
    /// width, never makes it wider.
    fn oblong(&self, node: &Node<'_>, label: Vec<Text>, band: Option<&ShownText>) -> Sized {
        let band = band.map(|band| Text::measured(band.clone(), small()));
        let inks = Inks::known(node.unknown != Some(Unknown::Callee));
        let width = oblong_width(&label);
        let band_height = if band.is_some() { style::band_height() } else { 0 };
        let places = places(node, up(style::square().max(band_height + label_height(&label) + 2 * style::grid())));
        let height = places.height;
        let mut shapes = Vec::new();
        let below = body(&inks, band.as_ref(), band_insets(node), width, height, &mut shapes);
        let row = line_height(label_size());
        let top = below + (height - below) / 2 - row * label.len() as i64 / 2;
        for (index, line) in label.iter().enumerate() {
            let middle = top + row * index as i64 + row / 2;
            shapes.push(line.centred(width / 2, middle, inks.ink));
        }
        let drawn = self.terminals(node, &places, width, &mut shapes);
        let order = self.compact_marks(node, width, height, "node.title", &mut shapes);
        Sized { latent_order: latent_order(node, None), ..compact(width, height, shapes, drawn, order) }
    }

    /// A block in standard view (notation 3.1, with the numbers decided at step 2 of M0v): the name as a header, the
    /// library in muted ink, named terminals on lines 24 apart. `banded`: its compact block has a band. The header takes
    /// the colour that its compact block shows, and the outline its `stroke`; the body stays neutral.
    fn standard(&self, node: &Node<'_>, title: &str, banded: bool) -> Sized {
        let lines = lines(&node.inputs, &node.outputs);
        let title_text = Text::new(title, any_text(), large());
        // The library, up to the last dot of what is drawn, in `ink.muted`.
        let drawn = title_text.shown.text();
        let library = drawn.rfind('.').filter(|_| matches!(node.kind, Kind::Call { .. })).map(|dot| dot + 1);
        let always = node.always.then(|| Text::new("always", any_text(), medium()));
        let category = category_box(node);
        // The element of a node of `ui`, when the panel has none of that name.
        let element = drawn.find(' ').filter(|_| node.unknown == Some(Unknown::Part) && matches!(node.kind, Kind::Ui { .. })).map(|space| space + 1);
        let mut header = style::side() + title_text.width + element.map_or(0, |_| 2 * AROUND_A_NAME) + style::side();
        if let Some(category) = &category {
            header += style::grid() + category.width;
        }
        if let Some(always) = &always {
            header += style::grid() + always.width + 2 * style::padding();
        }
        let names = |terminal: &Terminal, constant: bool| -> (Text, Option<Text>, Option<ConstantBox>) {
            let name = Text::new(&terminal.name, any_text(), large());
            let unit = terminal.seldom().unknown_type.clone().or_else(|| terminal.unit.as_ref().map(|unit| format!("[{unit}]")));
            let unit = unit.map(|unit| Text::new(&unit, any_text(), medium()));
            let boxed = if constant { terminal.constant.as_ref().map(|constant| ConstantBox::whole(constant, terminal.family)) } else { None };
            (name, unit, boxed)
        };
        // The box of a unit that is not in the table, off the name and off the edge.
        let around = |terminal: &Terminal| if terminal.seldom().unknown_type.is_some() { AROUND_A_NAME } else { 0 };
        let around_units: i64 = node.outputs.iter().map(|output| 2 * around(output)).max().unwrap_or(0);
        let side_width = |(name, unit, boxed): &(Text, Option<Text>, Option<ConstantBox>)| {
            name.width + unit.as_ref().map_or(0, |unit| style::padding() + unit.width) + boxed.as_ref().map_or(0, |boxed| style::grid() + boxed.width)
        };
        let mut widest = 0;
        let mut rows = Vec::new();
        for line in &lines {
            let input = line.0.and_then(|index| node.inputs.get(index)).map(|terminal| names(terminal, true));
            let output = line.1.and_then(|index| node.outputs.get(index)).map(|terminal| names(terminal, false));
            let width = match (&input, &output) {
                (Some(input), Some(output)) => style::side() + side_width(input) + style::between() + side_width(output) + style::side(),
                (Some(one), None) | (None, Some(one)) => style::side() + side_width(one) + style::side(),
                (None, None) => 0,
            };
            widest = widest.max(width + around_units);
            rows.push((input, output));
        }
        let width = up(style::standard_width().max(header).max(widest));
        let count = lines.len().max(1) as i64;
        let height = style::first_line() + style::pitch() * (count - 1) + style::last_line();
        let block = match &node.kind {
            Kind::Call { block, .. } | Kind::Ui { block, .. } => block.as_deref(),
            _ => None,
        };
        let colours = block.map(|block| block.colours).unwrap_or_default();
        let inks = if node.unknown == Some(Unknown::Callee) { Inks::known(false) } else { Inks::of(&colours) };
        let banded = banded && !self.neutral_blocks && !block.is_some_and(|block| matches!(block.band, Some(BandPlace::Hidden)));
        // The ink of a name that is not known goes on no colour.
        let named = node.unknown != Some(Unknown::Callee);
        let coloured = Inks::header(&colours).or_else(|| banded.then_some((inks.band, inks.band_text))).filter(|_| named);
        let outline = |fill: Option<Colour>, stroke: Option<Colour>| Shape::Rect {
            x: 0,
            y: 0,
            width,
            height,
            radius: style::radius(),
            paint: if stroke.is_some() { inks.outlined(fill) } else { Paint::inks(fill, None, 0) },
        };
        // The body in `node.fill`, whatever the block writes: it holds the names, the constants and the colours of the wires.
        let fill = Some(Colour::Token("node.fill"));
        let mut shapes = Vec::new();
        if let Some((header, _)) = coloured {
            shapes.push(outline(fill, None));
            rounded_top(header, width, style::standard_header().min(height), &mut shapes);
        } else {
            shapes.push(outline(fill, Some(inks.stroke)));
        }
        shapes.push(Shape::Poly {
            points: vec![(0, style::standard_header()), (width, style::standard_header())],
            closed: false,
            paint: Paint::stroke("node.divider", style::outline()),
        });
        if coloured.is_some() {
            shapes.push(outline(None, Some(inks.stroke)));
        }
        // The header: the library part muted, the name in the ink of titles; on a colour, both in the ink that it holds.
        let (library_ink, name_ink) = match coloured {
            Some((_, ink)) => (ink, ink),
            None if !named => (HOLE_TOKEN, HOLE_TOKEN),
            None => ("ink.muted", "node.title"),
        };
        let mut x = style::side();
        match library.or(element) {
            Some(split) => {
                let (muted, name) = (drawn.get(..split).unwrap_or_default(), drawn.get(split..).unwrap_or_default());
                let muted = Text::measured(ShownText::plain(muted), large());
                shapes.push(muted.at(x, style::standard_header() / 2, if element.is_some() { name_ink } else { library_ink }));
                x += muted.width;
                let name = Text::measured(ShownText::plain(name), large());
                if element.is_some() {
                    shapes.extend(unknown_name(&name, x + AROUND_A_NAME, style::standard_header() / 2, Detail::Label));
                    x += 2 * AROUND_A_NAME;
                } else {
                    shapes.push(name.at(x, style::standard_header() / 2, name_ink));
                }
                x += name.width;
            }
            None => {
                shapes.push(title_text.at(x, style::standard_header() / 2, name_ink));
                x += title_text.width;
            }
        }
        // The category of an error, text of the call that no wire brings, after its name (notation 2.7).
        let mut category_at = None;
        if let Some(category) = &category {
            x += style::grid();
            shapes.extend(category.shapes(x, style::standard_header() / 2));
            category_at = Some(category.area(x, style::standard_header() / 2));
            x += category.width;
        }
        if let Some(always) = &always {
            x += style::grid();
            shapes.push(Shape::Rect {
                x,
                y: style::standard_header() / 2 - style::grid(),
                width: always.width + 2 * style::padding(),
                height: 2 * style::grid(),
                radius: 300,
                paint: Paint::fill("badge.fill"),
            });
            shapes.push(always.at(x + style::padding(), style::standard_header() / 2, "badge.text"));
        }
        if node.after {
            shapes.push(order_terminal(0, style::standard_header() / 2));
        }
        let mut inputs = vec![(0, 0); node.inputs.len()];
        let mut outputs = vec![(width, 0); node.outputs.len()];
        let mut constants = vec![None; node.inputs.len()];
        for (index, (line, (input, output))) in lines.iter().zip(&rows).enumerate() {
            let y = style::first_line() + style::pitch() * index as i64;
            if let Some(at) = line.0.and_then(|at| inputs.get_mut(at)) {
                *at = (0, y);
            }
            if let Some(at) = line.1.and_then(|at| outputs.get_mut(at)) {
                *at = (width, y);
            }
            if let (Some(terminal_of), Some((name, unit, boxed))) = (line.0.and_then(|at| node.inputs.get(at)), input) {
                shapes.extend(terminal(terminal_of.family, 0, y, 100, false));
                shapes.push(name.shown_from(style::side(), y, "node.title", Detail::Name));
                let mut x = style::side() + name.width;
                if let Some(unit) = unit {
                    shapes.push(unit.shown_from(x + style::padding(), y, "ink.muted", Detail::Name));
                    x += style::padding() + unit.width;
                }
                if let Some(boxed) = boxed {
                    // The name stands between the terminal and the box: the line goes from one to the other.
                    let start = x + style::grid();
                    shapes.push(boxed.lead((x + style::padding() / 2, y), (start, y)));
                    shapes.extend(boxed.shapes(start, y));
                    if let Some(slot) = line.0.and_then(|at| constants.get_mut(at)) {
                        *slot = Some((start, boxed.top(y), boxed.width, boxed.height));
                    }
                }
            }
            if let (Some(terminal_of), Some((name, unit, _))) = (line.1.and_then(|at| node.outputs.get(at)), output) {
                shapes.extend(terminal(terminal_of.family, width, y, 100, terminal_of.ignored));
                let mut x = width - style::side();
                if let Some(unit) = unit {
                    let around = around(terminal_of);
                    x -= unit.width + around;
                    if around > 0 {
                        shapes.extend(unknown_name(unit, x, y, Detail::Name));
                    } else {
                        shapes.push(unit.shown_from(x, y, "ink.muted", Detail::Name));
                    }
                    x -= around + style::padding();
                }
                shapes.push(name.shown_from(x - name.width, y, "node.title", Detail::Name));
            }
        }
        // The tag of an element passed to a subfunction stands outside, a little before its terminal, as in compact view
        // (notation 3.1): it is no value, which the row would show; so do the pills of the wires. A constant is in its row.
        let half = style::terminal() / 2;
        let (mut left, mut reaches) = (half, vec![Vec::new(); node.inputs.len()]);
        for (((terminal_of, pills), slot), &(_, y)) in node.inputs.iter().zip(&mut reaches).zip(&mut constants).zip(&inputs) {
            let outsides: Vec<Outside> = Outside::of(terminal_of).into_iter().filter(|outside| !matches!(outside, Outside::Constant(_))).collect();
            let Some(nearest) = outsides.first() else { continue };
            // The rows are further apart than a pill is high: only those of one terminal meet.
            let starts = beside(&mut Vec::new(), y, -half - nearest.gap(), outsides.iter().map(Outside::size), BlockSide::Left);
            for (outside, &start) in outsides.iter().zip(&starts) {
                shapes.extend(outside.shapes(terminal_of.family, start, y));
                shapes.extend(outside.lead(terminal_of.family, (start + outside.width(), y), |short| (-short, y)));
                left = left.max(-start);
                match outside {
                    Outside::Wire(_) => pills.push((-start, 0)),
                    _ => *slot = Some((start, y - outside.height() / 2, outside.width(), outside.height())),
                }
            }
        }
        let order = node.after.then_some((0, style::standard_header() / 2));
        let latent_order = (!node.after).then_some((0, style::standard_header() / 2));
        Sized {
            left,
            right: half,
            inputs,
            outputs,
            order,
            latent_order,
            reaches,
            constants,
            category: category_at,
            ..Sized::new(width, height, shapes)
        }
    }

    /// The icon of the function, in the numbers its file writes (spec 11.1); its texts cut at 40 cells (decided at
    /// step 2 of M0v), the grid cutting the rest when it is drawn. `names` are those of its file, which for a primitive are
    /// not those of the program; `ink` is that of the shapes without an `accent`, which a `fill` of the block may change.
    pub fn icon(icon: &labcraft_graph::Icon, names: &Interner, ink: Token) -> IconDrawing {
        let number = |numeral: &Numeral| -> i64 {
            match numeral.kind {
                NumeralKind::Int(name) | NumeralKind::Float(name) => icon_number(names.resolve(name), numeral.negative),
                NumeralKind::Inf | NumeralKind::Nan => 0,
            }
        };
        let text_of = |value: i64| crate::svg::decimal(i128::from(value), ICON_DECIMALS);
        // In hundredths, exact in an f64 within the limit of a coordinate.
        let float = |value: i64| value as f64 / 100.0;
        let items = icon
            .items
            .iter()
            .map(|item| {
                let token = item.accent.as_ref().and_then(|path| accent(path, names)).unwrap_or(ink);
                // In hundredths of a unit of its grid: `check` held it within its bounds (`LC5019`).
                let width = (labcraft_check::icon_width(item, names).unwrap_or(labcraft_check::ICON_STROKE) * 100.0).round() as i64;
                let (shape, drawn) = match &item.shape {
                    Written::Rect { from, to, radius } => {
                        // A rect is written by its corners, the SVG wants a corner and a size.
                        let (x1, x2, y1, y2) = (number(&from.x), number(&to.x), number(&from.y), number(&to.y));
                        let (width, height) = (x1.abs_diff(x2).try_into().unwrap_or(i64::MAX), y1.abs_diff(y2).try_into().unwrap_or(i64::MAX));
                        let radius = radius.as_ref().map(number);
                        (
                            IconShape::Rect {
                                x: text_of(x1.min(x2)),
                                y: text_of(y1.min(y2)),
                                width: text_of(width),
                                height: text_of(height),
                                radius: radius.map(text_of),
                            },
                            IconDrawn::Rect {
                                x: float(x1.min(x2)),
                                y: float(y1.min(y2)),
                                width: float(width),
                                height: float(height),
                                radius: float(radius.unwrap_or(0)),
                            },
                        )
                    }
                    Written::Circle { center, radius } => {
                        let (x, y, radius) = (number(&center.x), number(&center.y), number(radius));
                        (
                            IconShape::Circle { x: text_of(x), y: text_of(y), radius: text_of(radius) },
                            IconDrawn::Circle { x: float(x), y: float(y), radius: float(radius) },
                        )
                    }
                    Written::Line { from, to } => {
                        let (x1, y1, x2, y2) = (number(&from.x), number(&from.y), number(&to.x), number(&to.y));
                        (
                            IconShape::Line { x1: text_of(x1), y1: text_of(y1), x2: text_of(x2), y2: text_of(y2) },
                            IconDrawn::Line { from: (float(x1), float(y1)), to: (float(x2), float(y2)) },
                        )
                    }
                    // As written: `check` has read its syntax (`LC5008`), and the icon is drawn once per SVG.
                    Written::Path { data } => {
                        (IconShape::Path { data: data.to_string() }, IconDrawn::Path(labcraft_check::path_segments(data).unwrap_or_default()))
                    }
                    Written::Text { text: written, at, size } => {
                        let shown = text::show(&labcraft_check::read_escapes(written), any_text());
                        let (x, y, size) = (number(&at.x), number(&at.y), size.as_ref().map_or(1000, number));
                        (
                            IconShape::Text {
                                x: text_of(x),
                                y: text_of(y),
                                size: text_of(size),
                                runs: shown.runs.iter().map(|(ink, run)| Run { token: token_of(*ink, token), text: run.clone() }).collect(),
                            },
                            IconDrawn::Text { x: float(x), y: float(y), size: float(size) },
                        )
                    }
                };
                IconItem { shape, drawn, width, fill: item.fill, token }
            })
            .collect();
        // `check` refused an icon whose grid is not valid, which is never drawn.
        let grid = labcraft_check::icon_grid(icon, names).unwrap_or((32, 32));
        IconDrawing { grid, items }
    }
}

/// An accent token of an icon (spec 11.1): a token of notation 8 whose parts are names; `labcraft_check::icon_refused`
/// has already refused an icon whose accent is none, or a colour of a state of the viewer.
fn accent(path: &labcraft_graph::Path, names: &Interner) -> Option<Token> {
    let mut text = names.resolve(path.first).to_owned();
    for segment in &path.rest {
        text.push('.');
        text.push_str(names.resolve(*segment));
    }
    crate::theme::TOKENS.iter().map(|token| token.name).find(|name| *name == text)
}

/// The decimals of a number of an icon, those of every number of the SVG (cli.md 7.2): a hundredth of a grid of 32
/// drawn as wide as a block of 40 is little more than a hundredth of a unit, of a grid of 8 a twentieth.
const ICON_DECIMALS: u32 = 2;
/// A million, in hundredths. Beyond it a coordinate is far off any grid (`LC5009`) and is drawn as a million: the
/// icon is cut to its grid, so nothing that it shows changes, and no number of the SVG needs an exponent (cli.md 7.2).
const ICON_LIMIT: f64 = 1e8;

/// A number of an icon as its file writes it (`1_000`, `3e1`, `2.5`), in hundredths: read as a float, which gives the
/// same on every platform and in WASM, rounded to the nearest, and held within a million.
pub fn icon_number(written: &str, negative: bool) -> i64 {
    let value = written.replace('_', "").parse::<f64>().unwrap_or(0.0);
    let scaled = (value * 100.0).round().clamp(-ICON_LIMIT, ICON_LIMIT);
    // Within the limit, an exact integer of an f64; `as` saturates, and a NaN, which `clamp` keeps, gives 0.
    let magnitude = scaled as i64;
    if negative { -magnitude } else { magnitude }
}
