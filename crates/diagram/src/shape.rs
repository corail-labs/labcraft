//! What a drawing is made of (`docs/architecture.md`, 11.3): shapes with the name of their theme token, in integer
//! hundredths of a unit of the canvas. The canvas and the SVG paint only these.

use crate::style;
use labcraft_types::WireName;
use labcraft_types::text::Ink;
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// A drawing as data, for the web viewer (feature `serde`).
#[cfg(feature = "serde")]
#[path = "serial.rs"]
pub(crate) mod serial;

/// A box: `(x, y, width, height)`, in hundredths.
pub type Area = (i64, i64, i64, i64);

/// A token of the theme (notation 8), by its name: `node.fill`.
pub type Token = &'static str;

/// A colour of a fill or an outline: a token of the theme, or a colour that a file writes (spec 11.2), with the value
/// that notation 8 gives it in each theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Colour {
    Token(#[cfg_attr(feature = "serde", serde(with = "crate::shape::serial::token"))] Token),
    /// Its light and its dark value, `0xRRGGBB`.
    Written(style::Rgb, style::Rgb),
}

impl Colour {
    /// Its value in a theme, from the current style for a token.
    pub fn value(self, dark: bool) -> Option<style::Rgb> {
        match self {
            Colour::Token(token) => style::color(token, dark),
            Colour::Written(light, night) => Some(if dark { night } else { light }),
        }
    }

    /// The token, when it is one.
    pub fn token(self) -> Option<Token> {
        match self {
            Colour::Token(token) => Some(token),
            Colour::Written(..) => None,
        }
    }
}

/// How a shape is painted: a fill, an outline and its width, each optional.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Paint {
    pub fill: Option<Colour>,
    pub stroke: Option<Colour>,
    /// In hundredths of a unit.
    pub width: i64,
    /// The outline dashed: a value of a trace that no longer matches its files (notation 6.1).
    pub dashed: bool,
    /// From 0 to 100: a veil over what a run did not reach, an arm it did not take (notation 6.1). 100 elsewhere.
    pub opacity: u8,
}

impl Paint {
    pub const fn fill(token: Token) -> Paint {
        Paint::inks(Some(Colour::Token(token)), None, 0)
    }

    pub const fn stroke(token: Token, width: i64) -> Paint {
        Paint::inks(None, Some(Colour::Token(token)), width)
    }

    pub const fn both(fill: Token, stroke: Token, width: i64) -> Paint {
        Paint::inks(Some(Colour::Token(fill)), Some(Colour::Token(stroke)), width)
    }

    /// A fill and an outline of any colour, each optional.
    pub const fn inks(fill: Option<Colour>, stroke: Option<Colour>, width: i64) -> Paint {
        Paint { fill, stroke, width, dashed: false, opacity: 100 }
    }

    /// The token of its fill, when it is one.
    pub fn fill_token(&self) -> Option<Token> {
        self.fill.and_then(Colour::token)
    }

    /// The token of its outline, when it is one.
    pub fn stroke_token(&self) -> Option<Token> {
        self.stroke.and_then(Colour::token)
    }

    pub const fn dashed(self) -> Paint {
        Paint { dashed: true, ..self }
    }

    pub const fn veiled(self, opacity: u8) -> Paint {
        Paint { opacity, ..self }
    }
}

/// From which zoom a text is shown on the canvas (notation 7). The SVG shows every text.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Detail {
    /// A title of a frame, an arm or a tab, the glyph of a function terminal: at every zoom.
    Title,
    /// From 40 %.
    #[default]
    Label,
    /// The name of a terminal, its unit: from 75 %.
    Name,
}

impl Detail {
    /// Whether a text of this detail is shown at `zoom` (1 for 100 %).
    pub fn shown_at(self, zoom: f32) -> bool {
        match self {
            Detail::Title => true,
            Detail::Label => zoom >= style::factor(style::coarse_zoom()),
            Detail::Name => zoom >= style::factor(style::names_zoom()),
        }
    }
}

/// A node below the coarse zoom (notation 7, `zoom.coarse` of [`crate::style`]).
pub const COARSE_NODE: Paint = Paint::both("node.fill", "node.stroke", 100);

/// A fill under a text, that hides what passes under it and is shown and hidden with it (notation 5): the name of a
/// terminal of a frame, over the wire that leaves the terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Ground {
    #[cfg_attr(feature = "serde", serde(with = "crate::shape::serial::token"))]
    pub token: Token,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
}

/// A run of a text in one token.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Run {
    #[cfg_attr(feature = "serde", serde(with = "crate::shape::serial::token"))]
    pub token: Token,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Shape {
    Rect {
        x: i64,
        y: i64,
        width: i64,
        height: i64,
        radius: i64,
        paint: Paint,
    },
    Circle {
        x: i64,
        y: i64,
        radius: i64,
        paint: Paint,
    },
    /// A closed polygon, or an open line when `closed` is false.
    Poly {
        points: Vec<(i64, i64)>,
        closed: bool,
        paint: Paint,
    },
    /// The outline of a block (spec 11.4), closed, at `(x, y)`: its points, from that corner, are those of
    /// `Drawing::outlines` at the index `outline`, which every call of one function at one size shares. `extent` is the
    /// box of the points, `(left, top, right, bottom)` from that corner.
    Outline {
        x: i64,
        y: i64,
        outline: usize,
        extent: (i64, i64, i64, i64),
        paint: Paint,
    },
    /// A text in logical order, isolated, left to right (notation 2.3): `x` its start, `y` its baseline, `size` in
    /// hundredths, `width` what its cells take.
    Text {
        x: i64,
        y: i64,
        size: u32,
        width: i64,
        runs: Vec<Run>,
        /// Not in the SVG.
        detail: Detail,
        /// Drawn just before the text.
        ground: Option<Ground>,
    },
    /// The icon of a function (spec 11.1), its whole grid drawn `width` × `height` and cut to it: `icon` is its index in
    /// `Drawing::icons`, where each icon is once, however many calls show it.
    Icon {
        x: i64,
        y: i64,
        width: i64,
        height: i64,
        icon: usize,
    },
    /// A wire: an orthogonal polyline, its corners rounded (notation 2), drawn as its family says (notation 4.1).
    Wire {
        points: Vec<(i64, i64)>,
        style: WireStyle,
    },
}

/// How a wire is drawn (notation 4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WireStyle {
    #[cfg_attr(feature = "serde", serde(with = "crate::shape::serial::token"))]
    pub token: Token,
    /// In hundredths of a unit.
    pub width: i64,
    pub pattern: Pattern,
    /// A struct is sheathed: its core, in the fill of the frame it runs in.
    #[cfg_attr(feature = "serde", serde(with = "crate::shape::serial::option_token"))]
    pub core: Option<Token>,
    /// An array has a cross-tick per dimension every 8 units, within the width of the wire.
    pub ticks: u8,
    /// What a cut through the wire shows: the fill of the frame it runs in. Nothing is drawn outside the width of a
    /// wire: its pattern is cut into it (notation 4.1).
    #[cfg_attr(feature = "serde", serde(with = "crate::shape::serial::token"))]
    pub ground: Token,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Pattern {
    Solid,
    /// An error: a tape, chevrons cut into it every 8 units, in the direction of the flow.
    Chevrons,
    /// An order wire, thin and dotted.
    Dotted,
    /// A function reference.
    DashDot,
    /// A queue (0.7.0): a pipe, its core the ground, a bead in the colour of the wire every `wire.bead_step` in it.
    Beads,
    /// A notifier (0.7.0): dashed.
    Dashed,
}

impl Pattern {
    /// The dashes of the stroke, alternately a dash and a gap, in hundredths of a unit; none for a solid stroke.
    pub fn dashes(self) -> &'static [i64] {
        match self {
            Pattern::Dotted => &[150, 300],
            Pattern::DashDot => &[600, 300, 150, 300],
            Pattern::Dashed => &[400, 200],
            Pattern::Solid | Pattern::Chevrons | Pattern::Beads => &[],
        }
    }
}

impl WireStyle {
    /// The width of its core, in hundredths of a unit: within the outline of a sheath, or of the pipe of a queue.
    pub fn core_width(&self) -> i64 {
        let outline = if self.pattern == Pattern::Beads { PIPE_OUTLINE } else { SHEATH_OUTLINE };
        self.width - 2 * outline
    }

    /// The cross-ticks of an array, one per dimension every 8 units: alternately a dash and a gap, in hundredths of a
    /// unit; none when the wire has no tick.
    pub fn tick_dashes(&self) -> &'static [i64] {
        match self.ticks {
            0 => &[],
            1 => &[100, 700],
            2 => &[100, 200, 100, 400],
            _ => &[100, 200, 100, 200, 100, 100],
        }
    }
}

/// The outline of the sheath of a struct, each side of its core, in hundredths of a unit (notation 4.1).
pub const SHEATH_OUTLINE: i64 = 120;
/// The outline of the pipe of a queue, each side of its core (notation 4.1).
pub const PIPE_OUTLINE: i64 = 100;

/// How wide the stroke of a chevron cut into an error wire is, in hundredths of a unit.
pub const CHEVRON_STROKE: i64 = 90;

/// A point of an orthogonal polyline once its corners are rounded: the ends and straight points as they are, a corner as
/// a quadratic curve from `from` to `to` that bends toward `corner`, of radius `style::wire_radius` at most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    Point((i64, i64)),
    Round { from: (i64, i64), corner: (i64, i64), to: (i64, i64) },
}

/// The points of an orthogonal polyline with its corners rounded: one `Corner` per point (notation 4.1). Where it turns
/// back along its line, at a waypoint of the file (notation 2.2, #679), the point stays sharp, so that the wire reaches it.
pub fn corners(points: &[(i64, i64)]) -> Vec<Corner> {
    points
        .iter()
        .enumerate()
        .map(|(index, &(x, y))| {
            let (Some(&(px, py)), Some(&(nx, ny))) = (index.checked_sub(1).and_then(|before| points.get(before)), points.get(index + 1)) else {
                return Corner::Point((x, y));
            };
            if ((x - px).signum(), (y - py).signum()) == ((x - nx).signum(), (y - ny).signum()) {
                return Corner::Point((x, y));
            }
            let before = (x - px).abs() + (y - py).abs();
            let after = (nx - x).abs() + (ny - y).abs();
            let radius = style::wire_radius().min(before / 2).min(after / 2);
            Corner::Round {
                from: (x - (x - px).signum() * radius, y - (y - py).signum() * radius),
                corner: (x, y),
                to: (x + (nx - x).signum() * radius, y + (ny - y).signum() * radius),
            }
        })
        .collect()
}

/// The chevrons cut into an error wire along its polyline: each three points, pointing in the direction of the flow,
/// 1.8 long and 2.8 across, so that with their stroke they stay inside a wire of 4.
pub fn chevrons(points: &[(i64, i64)]) -> Vec<[(i64, i64); 3]> {
    rows(points, style::chevron_step()).iter().flat_map(Row::marks).map(|(at, way)| chevron(at, way)).collect()
}

/// The chevron at a point of a wire that runs that way.
pub(crate) fn chevron((x, y): (i64, i64), (dx, dy): (i64, i64)) -> [(i64, i64); 3] {
    let (back, side) = (90, 140);
    [(x - dx * back - dy * side, y - dy * back + dx * side), (x + dx * back, y + dy * back), (x - dx * back + dy * side, y - dy * back - dx * side)]
}

/// The diameter of a bead in the core of a queue wire, in hundredths of a unit (notation 4.1).
pub const BEAD: i64 = 160;

/// The centres of the beads in the core of a queue wire along its polyline, every `wire.bead_step`, as the chevrons of
/// an error are placed: none within `wire.radius` of a bend or an end (notation 4.1).
pub fn beads(points: &[(i64, i64)]) -> Vec<(i64, i64)> {
    rows(points, style::bead_step()).iter().flat_map(Row::marks).map(|(at, _)| at).collect()
}

/// The marks on one straight stretch of a wire: where the first is, the way that the wire runs there, and how many follow
/// it every `step`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Row {
    pub first: (i64, i64),
    pub way: (i64, i64),
    pub count: i64,
    pub step: i64,
}

impl Row {
    /// Each mark, with the way that the wire runs there.
    pub fn marks(&self) -> impl Iterator<Item = ((i64, i64), (i64, i64))> + use<> {
        let Row { first: (x, y), way: (dx, dy), count, step } = *self;
        (0..count).map(move |index| ((x + dx * step * index, y + dy * step * index), (dx, dy)))
    }
}

/// The marks of a polyline every `step`, the first at half a step: none within `wire.radius` of a bend or an end, where the
/// wire bends.
pub(crate) fn rows(points: &[(i64, i64)], step: i64) -> Vec<Row> {
    let mut found = Vec::new();
    if step <= 0 {
        return found;
    }
    let mut next = step / 2;
    let mut walked = 0i64;
    for pair in points.windows(2) {
        let (Some(&(x0, y0)), Some(&(x1, y1))) = (pair.first(), pair.get(1)) else { continue };
        let (dx, dy) = ((x1 - x0).signum(), (y1 - y0).signum());
        let length = (x1 - x0).abs() + (y1 - y0).abs();
        // Not on a corner, where the wire bends.
        let radius = style::wire_radius();
        while next < walked + radius && next <= walked + length - radius {
            next += step;
        }
        let room = walked + length - radius - next;
        if room >= 0 {
            let (offset, count) = (next - walked, room / step + 1);
            found.push(Row { first: (x0 + dx * offset, y0 + dy * offset), way: (dx, dy), count, step });
            next += step * count;
        }
        walked += length;
        next = next.max(walked + radius);
    }
    found
}

/// An icon as the SVG draws it: its grid and its items, in the numbers that the file writes.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IconDrawing {
    /// The width and the height of its grid, in units (`icon 48 32`, spec 11.1).
    pub grid: (u32, u32),
    pub items: Vec<IconItem>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IconItem {
    pub shape: IconShape,
    /// Its stroke, in hundredths of a unit of its grid (spec 11.1).
    pub width: i64,
    /// The same shape in numbers of its grid, a path in segments: what a canvas draws (decided at step 2 of M0v).
    pub drawn: IconDrawn,
    pub fill: bool,
    #[cfg_attr(feature = "serde", serde(with = "crate::shape::serial::token"))]
    pub token: Token,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum IconShape {
    Rect {
        x: String,
        y: String,
        width: String,
        height: String,
        radius: Option<String>,
    },
    Circle {
        x: String,
        y: String,
        radius: String,
    },
    Line {
        x1: String,
        y1: String,
        x2: String,
        y2: String,
    },
    Path {
        data: String,
    },
    /// Centred on `x`, its baseline at `y`.
    Text {
        x: String,
        y: String,
        size: String,
        runs: Vec<Run>,
    },
}

/// An item of an icon in numbers of its grid. A text keeps its runs in [`IconShape::Text`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum IconDrawn {
    Rect {
        x: f64,
        y: f64,
        width: f64,
        height: f64,
        radius: f64,
    },
    Circle {
        x: f64,
        y: f64,
        radius: f64,
    },
    Line {
        from: (f64, f64),
        to: (f64, f64),
    },
    Path(#[cfg_attr(feature = "serde", serde(with = "crate::shape::serial::segments"))] Vec<labcraft_check::PathSegment>),
    /// Centred on `x`, its baseline at `y`.
    Text {
        x: f64,
        y: f64,
        size: f64,
    },
}

impl Eq for IconDrawn {}

/// What a group of shapes stands for, in the forms of the reports (`docs/cli.md`, 7.2).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Group {
    /// `data-node`: the name of the line, `#close`, `@12`.
    pub node: String,
    /// The `<title>`: the full name of what it calls, as its tooltip.
    pub title: String,
    pub shapes: Vec<Shape>,
    /// `data-arm`: a branch of a `match` or a `handle`, its patterns as the text writes them (`other` for `_`, docs/cli.md
    /// 7.2), instead of a node.
    pub arm: Option<String>,
    /// A wire, instead of a node.
    pub wire: Option<WireOf>,
    /// The node it draws, or the structure whose arm it draws, by its index in [`Drawing::placed`]: what glides with
    /// it (notation 2.1). Not in the SVG.
    pub placed: Option<usize>,
    /// The innermost arm shown in tabs that holds it, by its index in [`Drawing::arms`]: it shows only when that arm and
    /// every arm around it are shown (notation 5.2). Not in the SVG.
    pub within: Option<usize>,
    /// The terminals of the frame of a body and their names, drawn over its wires (notation 5), instead of a node: with
    /// the title of its arm when the body is one, for its `data-arm`.
    pub terminals: Option<TerminalsOf>,
}

/// What a group of the terminals of a frame belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct TerminalsOf {
    /// The title of the arm, when the frame is that of an arm of a `match` or a `handle`.
    pub arm: Option<String>,
    /// Which of its shapes a zoom under `zoom.coarse` leaves out, from one index up to another: the terminals and the signs of
    /// the squares on the edge of a structure, which stay (notation 7). Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub fine: (usize, usize),
    /// What lies over the wires of its terminals (notation 5), each from one of its shapes up to another: a name with its unit, the
    /// constant of a default. The mark of such a wire draws it again. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub over_wires: Vec<(usize, usize)>,
    /// The box of the default of each input of the function that has one (notation 2), without its line: the name of the input, then
    /// from one of its shapes up to another. A run that gives another value draws it muted (6.1). Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub defaults: Vec<(String, (usize, usize))>,
}

impl Group {
    /// Whether it draws a node, a structure included: neither a wire, nor an arm, nor the terminals of a frame. The groups
    /// of the nodes come in the order of [`Drawing::placed`].
    pub fn is_node(&self) -> bool {
        self.wire.is_none() && self.arm.is_none() && self.terminals.is_none()
    }

    /// The line of an open wire (notation 2.7), in hundredths: the path of its group, which has no reader. Empty for
    /// another group.
    pub fn open_line(&self) -> &[(i64, i64)] {
        if self.wire.as_ref().is_none_or(|wire| wire.open.is_none()) {
            return &[];
        }
        self.shapes
            .iter()
            .find_map(|shape| match shape {
                Shape::Wire { points, .. } => Some(points.as_slice()),
                _ => None,
            })
            .unwrap_or_default()
    }
}

/// An arm of a `match` or a `handle` drawn in tabs (notation 5.2): its arms lie on one another, in one frame as large
/// as the largest, and the canvas shows the one that the view state chooses.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ArmOf {
    /// The structure, by the key that follows it across a change of the file ([`Placed::key`]).
    pub structure: String,
    /// Its rank among the arms of its structure, in the order of the text.
    pub arm: usize,
    /// The arm in tabs that holds its structure, by its index in [`Drawing::arms`].
    pub within: Option<usize>,
    /// The first and the last line of the file of its `yield`; 0 without one.
    #[cfg_attr(feature = "serde", serde(default))]
    pub yields: (u32, u32),
}

/// The tab of an arm in the header of its structure: where a click chooses it, and how it is drawn, shown or not.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Tab {
    /// The arm it shows when clicked, by its index in [`Drawing::arms`].
    pub arm: usize,
    /// Its structure, by its index in [`Drawing::placed`]: it glides with it.
    pub structure: usize,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    /// Painted when its arm is shown, and otherwise `other`.
    pub shown: Vec<Shape>,
    pub other: Vec<Shape>,
    /// Shown only while this arm is, by its index in [`Drawing::arms`]: the parts of a selector.
    pub when: Option<usize>,
    pub kind: TabKind,
    /// The title of its arm, as the list of a selector writes it.
    pub caption: String,
    /// Its arm waits on a notifier: its title in the colour of channels, in the list too (notation 5.3).
    pub channel: bool,
}

/// A tab of a row, or a part of the selector that stands for the row when its tabs do not hold in the width of the
/// frame (notation 5.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TabKind {
    Tab,
    /// `‹` or `›`: to the arm before or after.
    Step,
    /// The title of the arm shown: a click lists the arms.
    Name,
}

/// A reader of a wire: the form of the terminal it reaches, if it has one, and the path from the source to it.
pub type Reader = (Option<String>, Vec<(i64, i64)>);

/// What a wire stands for (`docs/cli.md`, 7.2): `data-wire`, `data-from`, `data-to`.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WireOf {
    /// The body that holds it, by its index in the graph. Not in the SVG.
    pub body: usize,
    /// Whether it carries an error. Not in the SVG.
    pub error: bool,
    /// Whether the file gives it waypoints (`via`), which it keeps whatever the rules say. Not in the SVG.
    pub via: bool,
    pub value: String,
    /// The terminal it leaves, when that has a form in the reports (`docs/cli.md`, 4.3).
    pub from: Option<String>,
    /// The terminals it reaches that have one.
    pub to: Vec<String>,
    /// Each reader: the form of the terminal it reaches, if it has one, and the whole path from the source to it, for
    /// the mark of a diagnostic that names it (`docs/cli.md`, 7.2). Not in the SVG.
    pub readers: Vec<Reader>,
    /// Its exact type as the language writes it, for its tooltip (notation 4.1). Not in the SVG.
    pub ty: String,
    /// The whole conversions that its pills show in part (`f32→f64`, notation 4.2), in the order of its readers: its
    /// `data-conversion` (`docs/cli.md`, 7.2).
    pub conversions: Vec<String>,
    /// Where its value comes from in a trace, by its index in [`crate::values::TracePlan::sources`]; none for an order
    /// wire. Not in the SVG.
    pub source: Option<u32>,
    /// Whether its value starts in this body, where its bubble shows: not a value that enters by a notch, which shows
    /// outside (notation 6.1). Not in the SVG.
    pub starts: bool,
    /// Its wires as an editing command names them (commands.md 9.2), `value -> node.input`, `value -> output`, one per
    /// reader that a command can name: all of them selected are the whole value, some of them its branches (notation 2.5). A `yield` has the
    /// patterns of its arm when another arm of its structure yields the same value to the same output, which the name
    /// alone does not tell apart (`view.select`). A reader that no command names (a node with no name) has none. Not in
    /// the SVG.
    pub named: Vec<WireName>,
    /// The node it leaves and the nodes it reaches, by [`Placed::key`]: for what feeds a node and what it feeds
    /// (notation 2.6, Alt+Left and Alt+Right). None for a terminal of a frame. Not in the SVG.
    pub from_node: Option<String>,
    pub to_nodes: Vec<String>,
    /// By reader, in the order of `readers`: the wire as `wire.route` and a `wire` entry of `layout` name it (spec 11),
    /// which also names the wires into a structure and those to its `next`, `until`, `collect` or `yield`; none for a
    /// value with no name. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub entries: Vec<Option<String>>,
    /// By reader: whether the file gives that wire waypoints (`via`). Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub vias: Vec<bool>,
    /// By reader: when it is the notifier of an arm of an `events`, the source that the arm writes, which no node goes
    /// into, its name as the commands name it (`quit -> h.source.quit`, commands.md 9.2); none for another reader. Not in
    /// the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub arm_sources: Vec<Option<String>>,
    /// By reader, in the order of `readers`: the branch that "Remove this branch" takes away (notation 2.6), none for a
    /// reader that `wire.disconnect` does not take, one with no name (`named`) or the notifier of an arm. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub branches: Vec<Option<BranchOf>>,
    /// The line of the file that leaves it open (spec 11), for the mark of its `LC5025`; none for a wire that reaches a reader.
    /// Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub left_open: Option<u32>,
    /// For an open wire, its end and its waypoints as the file writes them (spec 11), which the editor takes up again
    /// (notation 2.7); none for a wire that reaches a reader. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub open: Option<OpenPoints>,
}

/// What a selection takes of a wire (notation 2.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Taken {
    Nothing,
    /// Every branch of its value.
    Whole,
    /// The branches to these readers, by their index in [`WireOf::readers`], and not every one that a command takes away.
    Branches(BTreeSet<usize>),
}

impl WireOf {
    /// What a selection takes of it, `selected` saying whether it names this wire (`view.select`): the branches it names,
    /// and the whole value when it names each one that `wire.disconnect` takes away (notation 2.5).
    pub fn taken(&self, selected: impl Fn(&WireName) -> bool) -> Taken {
        if !self.named.iter().any(&selected) {
            return Taken::Nothing;
        }
        let (mut taken, mut left) = (BTreeSet::new(), false);
        for (reader, branch) in self.branches.iter().enumerate() {
            match branch {
                Some(branch) if selected(&branch.wire) => {
                    taken.insert(reader);
                }
                Some(_) => left = true,
                None => {}
            }
        }
        // None taken: a name that no branch has, that of the notifier of an arm.
        if left && !taken.is_empty() { Taken::Branches(taken) } else { Taken::Whole }
    }

    /// The nodes that the branches to `readers` reach, by [`Placed::key`].
    pub fn nodes_of<'a>(&'a self, readers: &'a BTreeSet<usize>) -> impl Iterator<Item = &'a str> {
        readers.iter().filter_map(|&reader| self.branches.get(reader)?.as_ref()?.node.as_deref())
    }

    /// The readers whose branch runs along the segment nearest `at`, within `reach`, both in hundredths: the one reader
    /// of a branch of its own, every reader that shares a trunk or a junction (notation 2.6, "Remove this branch"), none
    /// away from the wire.
    pub fn readers_at(&self, at: (i64, i64), reach: i64) -> Vec<usize> {
        // How far `at` is from the orthogonal segment `a`–`b`, along the axis where it is farther.
        let distance = |a: (i64, i64), b: (i64, i64)| {
            let x = at.0.clamp(a.0.min(b.0), a.0.max(b.0));
            let y = at.1.clamp(a.1.min(b.1), a.1.max(b.1));
            (at.0 - x).abs().max((at.1 - y).abs())
        };
        let nearest: Vec<Option<i64>> = self
            .readers
            .iter()
            .map(|(_, points)| {
                points
                    .windows(2)
                    .filter_map(|pair| match pair {
                        [a, b] => Some(distance(*a, *b)),
                        _ => None,
                    })
                    .min()
            })
            .collect();
        let Some(least) = nearest.iter().flatten().copied().min().filter(|&least| least <= reach) else { return Vec::new() };
        nearest.iter().enumerate().filter(|(_, found)| **found == Some(least)).map(|(reader, _)| reader).collect()
    }

    /// The branch that a click at `at` selects alone (notation 2.5), by its readers, within `reach`, both in hundredths: the one
    /// of the readers that [`WireOf::readers_at`] gives, which "Remove this branch" takes away there. None along what another
    /// branch shares, one that no command names included, and on a wire of one branch that a command takes.
    pub fn branch_at(&self, at: (i64, i64), reach: i64) -> Option<BTreeSet<usize>> {
        let mut along = self.readers_at(at, reach).into_iter().map(|reader| self.branches.get(reader)?.as_ref().map(|branch| &branch.wire));
        let name = along.next()??;
        if !along.all(|other| other == Some(name)) {
            return None;
        }
        match self.taken(|other| other == name) {
            Taken::Branches(readers) => Some(readers),
            Taken::Nothing | Taken::Whole => None,
        }
    }

    /// What a right-click at `at` can take away (notation 2.6), within `reach`, both in hundredths: the branches of the
    /// readers that [`WireOf::readers_at`] gives; one alone is "Remove this branch". Nothing on a wire of one branch that
    /// `wire.disconnect` takes, which Delete takes away (decision of the owner, 2026-12-18): a reader that no command
    /// names (the notifier of an arm, a node with no name) does not count, nor a second reader of the same name.
    pub fn branches_at(&self, at: (i64, i64), reach: i64) -> Vec<&BranchOf> {
        let named: BTreeSet<&WireName> = self.branches.iter().flatten().map(|branch| &branch.wire).collect();
        if named.len() < 2 {
            return Vec::new();
        }
        self.readers_at(at, reach).into_iter().filter_map(|reader| self.branches.get(reader)?.as_ref()).collect()
    }
}

/// A branch of a wire that `wire.disconnect` takes away alone (notation 2.6).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BranchOf {
    /// The wire as `wire.disconnect` names it, with its arm when the name alone is ambiguous.
    pub wire: WireName,
    /// Its reader as the context menu names it: the node alone when it reads the value once (`a`), its input when it reads
    /// it more than once (`a.x`, `a.y`), the part of a structure or the output otherwise (decision of the owner,
    /// 2026-12-18).
    pub reader: String,
    /// The node it reaches, by [`Placed::key`], a structure too; none for an output or what a body gives its structure.
    #[cfg_attr(feature = "serde", serde(default))]
    pub node: Option<String>,
    /// For the wire to a notch that nothing in its structure reads (spec 11), which no node goes into: the name by which the value enters there.
    #[cfg_attr(feature = "serde", serde(default))]
    pub unread: Option<String>,
}

/// The end and the waypoints of an open wire, in hundredths from the top-left corner of the frame of its value (spec 11).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OpenPoints {
    pub at: (i64, i64),
    pub via: Vec<(i64, i64)>,
    /// For a branch, the wire of its value up to its junction, its first waypoint, where its line starts (notation 2.4,
    /// #853); empty for one that runs from its source.
    pub trunk: Vec<(i64, i64)>,
}

/// What the tooltip says over an area of the canvas: a terminal, its name, its exact type, and the default of an input
/// that no argument wires (notation 3.2, 4.1). Not in the SVG.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Hint {
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub text: String,
    /// The node it belongs to, or the structure whose frame holds it, by its index in [`Drawing::placed`]: it glides with
    /// it.
    pub placed: Option<usize>,
    /// As [`Group::within`].
    pub within: Option<usize>,
    /// A terminal of the frame of the function, as `view.select` names it, `input x` or `output x`: a click on it selects
    /// it (notation 2.6). None for a terminal of a node or of the frame of a structure.
    pub selects: Option<String>,
}

/// The pill of a field on a wire into an input (notation 3.3), which a click opens the list of the fields on (notation 2.7, "A field of a
/// struct").
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FieldPill {
    /// The field, as a path writes it after the value where the wire starts (`high`, `source.limit`), also when a second name reads it
    /// (`m = step.high`).
    pub path: String,
    /// Where it is drawn.
    pub area: Area,
    /// The value that its wire carries, as [`Port::value`] says it, and the group of that wire.
    pub value: String,
    pub group: Option<usize>,
    pub of: PillOf,
}

/// What of an input the wire of a pill gives: what a command names to replace it (commands.md 9.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PillOf {
    /// All that the name of the input stands for: its value, or the start of a range.
    Input,
    /// The end of a range, `y.i.1` for the input `y.i`.
    End,
    /// An element of an array written there (`same([s.low, s.high])`), which no command names.
    Element,
}

/// A terminal where a wire starts or ends, as the wiring of the editor needs it (notation 2.5, 2.6): the canvas judges a
/// wire on these before `wire.connect` judges it again (architecture 12.6). Not in the SVG.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Port {
    /// Where its wire meets it, in hundredths.
    pub x: i64,
    pub y: i64,
    /// The node it belongs to, or the structure whose frame holds it, by its index in [`Drawing::placed`]; none for a
    /// terminal of the frame of the function.
    pub placed: Option<usize>,
    /// As [`Group::within`].
    pub within: Option<usize>,
    /// The body where its wire lies, by its index in the graph; for a notch, and for the input of the structure where its value enters,
    /// the one that binds the name that the notch shows.
    pub body: usize,
    /// Whether it takes a wire: an input of a node, its `after:`, an output of the function. Otherwise a wire starts
    /// there: an output of a node, an input of the function, a value that a frame gives its body.
    pub input: bool,
    /// The `after:` of a node (R-15): it takes an order wire from any value.
    pub order: bool,
    /// An `after:` that the call does not have yet, where it would stand (notation 2.7, "The first `after:` of a node"):
    /// not drawn, the editor shows it on hover of its node and while a wire is drawn, and a wire ended there writes it.
    /// These come after every other port.
    #[cfg_attr(feature = "serde", serde(default))]
    pub latent: bool,
    /// A terminal of a frame: of the function, or of the body of a structure.
    #[cfg_attr(feature = "serde", serde(default))]
    pub frame: bool,
    /// The box of the square on the edge of a structure that it is a terminal of, where a value crosses (notation 5), in
    /// hundredths: its two terminals share it. None for another terminal, that of an arm unfolded too, which is not beside it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub square: Option<Area>,
    /// The terminal on the other side of its square on the edge of a loop (notation 5), by its index in [`Drawing::ports`]: that
    /// of the loop for that of its frame, and the reverse. None for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub facing: Option<usize>,
    /// For a notch, the group of the wires that leave it inside its frame, by its index in [`Drawing::groups`]: the arms of a
    /// structure in tabs share the place of the notch, so its place does not tell. None for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub leads: Option<usize>,
    /// A notch: an outer value read inside a structure, whose body ([`Port::body`]) is the one that binds it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub notch: bool,
    /// Its family, for an input that takes one family whatever its unit (a parameter of a primitive) and for the
    /// value that a wire from it carries; empty otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub family: String,
    /// Why no wire reaches this input yet, when none does (the template of `string.format`, spec 5.4;
    /// the source of an arm of an `events`, which has no name either); empty otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub never: String,
    /// As `wire.connect` names it (commands.md 9.2): its `to` for an input (`sq.b`, `msg.parts.2`, `n.after`,
    /// `output y`, the selector `m`, the carry `total.sum`, `n.next.x`, the `until` of `n`, a `collect` or a `yield` by
    /// the output it gives, a `collect` by its line, `@9`, when that name is not its own), its `from` for an output (a value, `dmm`, or `node.output`). Empty for what no command wires.
    pub name: String,
    /// The arm of a `yield`, by its patterns as the text writes them (`true`, `_`): what `wire.connect` takes as `arm`.
    /// Empty for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub arm: String,
    /// Its name in its node (`high`), or in the signature for a terminal of the frame (`limit`); empty for an input
    /// without a name.
    pub caption: String,
    /// Its type, by its index in [`Drawing::types`]; none when `check` does not know it, which takes anything.
    pub ty: Option<usize>,
    /// For an input of a type variable that holds a wire or a constant: the type of what it holds, by its index in [`Drawing::types`], where `ty` is
    /// that of another input (`0.5` in `core.add(n, 0.5)`, of `n`) or none (`2.0` in `core.neg(2.0)`). None for another terminal, or when `check`
    /// does not know it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub held: Option<usize>,
    /// The unit of its type, as its name shows it (`V`); none without one.
    #[cfg_attr(feature = "serde", serde(default))]
    pub unit: Option<String>,
    /// A value of a variadic parameter or an element of an array: what `input.remove_value` removes (notation 2.6).
    #[cfg_attr(feature = "serde", serde(default))]
    pub removable: bool,
    /// For an input of a type variable that another input settles (`core.sub(size, b)`): its type is that of the other,
    /// which a wire meets rather than fits (spec 3.4, `u16` and `i32` give an `i32`). False for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub meets: bool,
    /// The bound of that variable, which decides how two types meet (spec 3.5); none for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub bound: Option<labcraft_types::Bound>,
    /// The constant it holds as the file writes it, escapes kept: what a field in place opens with (notation 2.6); for an
    /// input of the function, its default. Empty for another terminal, or a constant above `LITERAL_BYTES`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub literal: String,
    /// Where the constant that it holds is drawn, its whole box (notation 2.7), for a hole too, and for the default of an
    /// input of the function: what the pointer asks. For an input of the function that is [`Port::required`], the `?` in the place of
    /// its default. None without one.
    #[cfg_attr(feature = "serde", serde(default))]
    pub constant: Option<Area>,
    /// An input of the function without a default, which a call must give (notation 2). False for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub required: bool,
    /// Whether the constant that it holds has a name that `check` does not know: no constant of the language. False for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub unknown: bool,
    /// Where the tag of the element that it names is drawn (notation 3.1), its whole box. None without one.
    #[cfg_attr(feature = "serde", serde(default))]
    pub tag: Option<Area>,
    /// How a field edits that constant in its box; None for a hole, and for what a field does not edit there.
    #[cfg_attr(feature = "serde", serde(default))]
    pub in_box: Option<InBox>,
    /// What a double-click on that constant does, by its shape; without one, on its dot, its hole or its empty terminal, by
    /// its type: the list of the values of an enumeration, an error, a function or a boolean, else [`Opening::Field`].
    #[cfg_attr(feature = "serde", serde(default))]
    pub opening: Opening,
    /// Whether that constant is a text or an array, which its corner enlarges (notation 2.7, "Size"); false otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub enlarges: bool,
    /// What it holds.
    pub holds: Holds,
    /// The value it gives, or that its wire carries; empty otherwise.
    pub value: String,
    /// For an input that takes an array written there or a range: the values that the elements or the bounds read, each once, in the order of the
    /// text, [`Port::value`] first. Empty otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub in_parts: Vec<String>,
    /// The wire at it, by its group in [`Drawing::groups`]: the one that ends there, or the one of every wire that starts there, whatever
    /// name each reader gives the value (`m = x`); for a notch, that of its value outside, none when the notch shows a field.
    pub group: Option<usize>,
    /// How a wire from it is drawn, in the style of its family (notation 4.1).
    pub style: WireStyle,
    /// The part of a structure that this terminal of its frame stands for, as `structure.remove_part` names it
    /// (`carry x`, `in x`, `collect y`, `until` of a `for`); empty for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub part: String,
    /// For a value that a frame gives its body (a carry, an `in` clause, an input of the function): whether a wire
    /// leaves it, that is, whether the body reads it. False for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub read: bool,
    /// For a terminal of the frame of the function: whether an `input x at y` or `output x at y` entry fixes its height
    /// (spec 11), which the editor marks with a pin (notation 2.4). For the terminal outside of a notch, whether `input total.k at y` does,
    /// and for that of an output of a structure, whether `output scaled.latest at y` does. False for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub fixed: bool,
    /// For an input whose wires read fields of the values where they start (`step.high`, notation 3.3): the pill of each, in the order of
    /// the text, the bounds of a range and the elements of an array written there included. An input without a name, where an outer value
    /// crosses the edge of a structure, has one too. Empty for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub pills: Vec<FieldPill>,
    /// For the input of a structure where a carry starts: whether the text writes the type of the carry
    /// (`carry n: f64 = 1`), which a named constant cannot keep (notation 2.6, "A carry made a notch"). False otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub typed: bool,
    /// For the input of a structure where a carry starts: whether its initial value gives the carry no type, a hole or
    /// `[]`, so that it keeps the type it writes (notation 2.6, "The type of a carry"). False otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub untyped_start: bool,
    /// For the input of a structure where a carry that writes its type starts from a constant: the type of that constant
    /// where nothing is expected (spec 3.4), the one the carry would have without its written type (#829). None otherwise,
    /// and for a constant whose type it does not tell.
    #[cfg_attr(feature = "serde", serde(default))]
    pub literal_type: Option<String>,
    /// For the input of a structure where a carry starts: why the carry cannot give way to its initial value, as
    /// `structure.inline_carry` says it (notation 2.6, "A carry made a notch"). None when it can, and for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub no_notch: Option<String>,
    /// For a terminal of the frame of the function: the kind of the element that "Add to the front panel" adds for it
    /// (notation 2.6), a control for an input, an indicator for an output. Empty when no kind shows its type in that direction,
    /// for a type that is not known, for an element parameter and for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub on_panel: String,
    /// For a notch that an entry of `layout` alone makes (`input total.k at 48`, spec 11), on either side of the edge: nothing inside its
    /// structure reads its value. False for another terminal.
    #[cfg_attr(feature = "serde", serde(default))]
    pub unread: bool,
    /// For the input of a structure where an outer value enters, and for the terminal inside when nothing reads it yet: the name that enters
    /// there, when it is not the one shown: `m` for `m = k`, which shows `k`. Empty otherwise ([`Port::enters_as`]).
    #[cfg_attr(feature = "serde", serde(default))]
    pub second_name: String,
}

impl Drawing {
    /// Which of [`Drawing::arms`] show, when each structure shows the arm whose rank `chosen` gives for its key: the first
    /// when it has none of that rank.
    pub fn arms_shown(&self, chosen: impl Fn(&str) -> usize) -> Vec<bool> {
        let counts: HashMap<&str, usize> = self.arms.iter().fold(HashMap::new(), |mut counts, arm| {
            *counts.entry(arm.structure.as_str()).or_insert(0) += 1;
            counts
        });
        let mut result: Vec<bool> = Vec::with_capacity(self.arms.len());
        for arm in &self.arms {
            let count = counts.get(arm.structure.as_str()).copied().unwrap_or(1);
            let chosen = chosen(&arm.structure);
            let chosen = if chosen < count { chosen } else { 0 };
            // An arm comes after the arm that holds its structure.
            let around = arm.within.is_none_or(|within| result.get(within).copied().unwrap_or(false));
            result.push(around && arm.arm == chosen);
        }
        result
    }

    /// Whether `tab` shows, `arms` being those of [`Drawing::arms_shown`]: with its structure, and a part of a selector with
    /// the arm that it stands for.
    pub fn tab_shown(&self, arms: &[bool], tab: &Tab) -> bool {
        let visible = |arm: Option<usize>| arm.is_none_or(|arm| arms.get(arm).copied().unwrap_or(false));
        self.arms.get(tab.arm).is_some_and(|arm| visible(arm.within)) && visible(tab.when)
    }

    /// How far left the terminals of the placed node `placed` stand, in hundredths: its left edge, or the furthest terminal
    /// outside of a square on the edge of a structure (notation 5).
    pub(crate) fn furthest_left(&self, placed: usize) -> i64 {
        let edge = self.placed.get(placed).map_or(0, |node| node.x);
        self.ports.iter().filter(|port| port.placed == Some(placed) && !port.frame).map(|port| port.x).fold(edge, i64::min)
    }
}

impl Port {
    /// Whether it is the template of a `string.format` (spec 5.4): an input that takes only text written in it, edited in
    /// its box as a text (notation 2.7, #793), unlike another input that takes no wire.
    pub fn is_template(&self) -> bool {
        self.input && self.never == crate::graph::TEMPLATE
    }

    /// Whether it is an argument of a name that the callee does not have (notation 3.4): it takes nothing, and what it holds can only be
    /// taken away.
    pub fn is_no_input(&self) -> bool {
        self.input && self.never == crate::graph::NO_INPUT
    }
}

/// A field of a struct, as a path reads it after the value (`source.limit`), and its type, by its index in
/// [`Drawing::types`]; none when `check` does not know it.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FieldOf {
    pub path: String,
    pub ty: Option<usize>,
    /// Its family, as [`Port::family`] writes that of a value.
    pub family: String,
}

/// What a terminal holds (notation 2.5): an input is wired, given a constant, left to its default, a hole, or a required
/// input that nothing reaches.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Holds {
    /// An output, or an input that takes nothing yet and needs nothing (`after:`).
    Nothing,
    /// A wire, of the value [`Port::value`].
    Wire,
    /// A constant, as the text writes it.
    Constant(String),
    /// Its default, as the text writes it.
    Default(String),
    /// A hole, `?` (spec 5.1). On an output, that of a hole on a line of its own (`b = ?`), which a wire fills.
    Hole,
    /// A required input that the call leaves out (`LC2101`).
    Missing,
}

/// The category of an `errors.make` or an `errors.raise_if`, text of the call with no terminal (notation 2.7).
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CategoryBox {
    /// Where its box is.
    pub area: Area,
    /// As the file writes it (`io.timeout`), empty for a hole.
    pub text: String,
    /// What `input.set_constant` takes as `to`: `b.category`.
    pub to: String,
}

/// The elements of an enlarged array (notation 2.7, "Size").
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ArrayBox {
    /// Each element shown, from the first, at its place: `input.set_constant` takes `k.1` for the second of `k`.
    pub elements: Vec<ElementBox>,
    /// How many elements it has: the place of one that `+` adds.
    pub count: usize,
    /// The column of the places, on the left of the box, in hundredths: a double-click there opens the field of the whole
    /// array, one on an element its own.
    pub places: Area,
    /// The `+` under the box, which adds one, in hundredths.
    pub plus: Area,
    /// The type of an element as the language writes it, for the list of its values; empty when `check` does not know it.
    pub element_ty: String,
    /// How a field edits an element in its line, its text after the column of the places; None for an element that is
    /// neither a text nor a number.
    #[cfg_attr(feature = "serde", serde(default))]
    pub in_box: Option<InBox>,
    /// In the window, when its elements do not all hold: its lines, which go up and down in its box; `elements` then
    /// has every element of them, each at its place as if the box showed them all from its top. None otherwise, and
    /// always in an export, whose box ends in a last line `…`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub scroll: Option<ArrayScroll>,
}

/// The lines of an enlarged array whose elements do not all hold, in the window (notation 2.7, "Size"): they go up in its
/// box by an offset that the window keeps, in hundredths, which no command writes; a scroll bar on the right of the box
/// says where they are.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ArrayScroll {
    /// The box, which shows the lines, in hundredths.
    pub area: Area,
    /// Each line, from the first, as if the box showed them all from its top: an element each, 256 at most
    /// (notation 2.7), the last `…` when more do not hold.
    pub rows: Vec<Vec<Shape>>,
}

/// The width of the track of the scroll bar of an enlarged array.
const TRACK: i64 = 300;
/// How far the right edge of the track is from the right of the box: clear of the stroke of the bracket.
const TRACK_RIGHT: i64 = 160;
/// How far the track starts below the top of the box.
const TRACK_TOP: i64 = 200;
/// How far the track ends above the bottom of the box: clear of the corner that enlarges it (notation 2.7), drawn 11 up,
/// in a box [`ROOM_FOR_CORNER`] high at least; as far as from its top in a smaller one, whose thumb needs the room.
const TRACK_BOTTOM: i64 = 1200;
const ROOM_FOR_CORNER: i64 = 4800;
/// The shortest thumb.
const LEAST_THUMB: i64 = 800;

impl ArrayScroll {
    /// How high its lines are, all of them.
    fn whole(&self) -> i64 {
        crate::constant::LINE * self.rows.len() as i64
    }

    /// How far its lines go up at most: the last one at the bottom of the box.
    pub fn most(&self) -> i64 {
        (self.whole() - self.area.3).max(0)
    }

    /// `offset`, kept between its first line on top and its last at the bottom.
    pub fn clamped(&self, offset: i64) -> i64 {
        offset.clamp(0, self.most())
    }

    /// The lines that show, whole or in part, the lines `offset` up.
    pub fn shown(&self, offset: i64) -> std::ops::Range<usize> {
        let line = crate::constant::LINE;
        let first = usize::try_from(offset.max(0) / line).unwrap_or(0);
        let end = usize::try_from((offset + self.area.3 + line - 1) / line).unwrap_or(0);
        first.min(self.rows.len())..end.min(self.rows.len())
    }

    /// Where `area`, a line as if the box showed them all from its top, shows with the lines `offset` up: what of it the
    /// box holds; none when it does not show.
    pub fn visible(&self, (x, y, width, height): Area, offset: i64) -> Option<Area> {
        let (top, bottom) = ((y - offset).max(self.area.1), (y - offset + height).min(self.area.1 + self.area.3));
        (bottom > top).then_some((x, top, width, bottom - top))
    }

    /// The offset that shows line `line` whole from `offset`, moving the lines the least.
    pub fn showing(&self, offset: i64, line: usize) -> i64 {
        let top = crate::constant::LINE * line as i64;
        let bottom = top + crate::constant::LINE;
        let offset = if top < offset {
            top
        } else if bottom > offset + self.area.3 {
            bottom - self.area.3
        } else {
            offset
        };
        self.clamped(offset)
    }

    /// The track of its scroll bar, on the right of the box.
    pub fn track(&self) -> Area {
        let (x, y, width, height) = self.area;
        let bottom = if height >= ROOM_FOR_CORNER { TRACK_BOTTOM } else { TRACK_TOP };
        (x + width - TRACK_RIGHT - TRACK, y + TRACK_TOP, TRACK, (height - TRACK_TOP - bottom).max(0))
    }

    /// Its thumb, the lines `offset` up: the share of the lines that the box shows, at its place along the track,
    /// [`LEAST_THUMB`] long at least.
    pub fn thumb(&self, offset: i64) -> Area {
        let (x, y, width, length) = self.track();
        let size = (length * self.area.3 / self.whole().max(1)).max(LEAST_THUMB).min(length);
        let most = self.most();
        let at = if most > 0 { (length - size) * self.clamped(offset) / most } else { 0 };
        (x, y + at, width, size)
    }

    /// The offset when the thumb, dragged from where it was with the lines `from` up, has moved `dy` down.
    pub fn dragged(&self, from: i64, dy: i64) -> i64 {
        let (_, _, _, length) = self.track();
        let (_, _, _, size) = self.thumb(from);
        let room = length - size;
        if room > 0 { self.clamped(from + dy * self.most() / room) } else { self.clamped(from) }
    }

    /// The offset after a click on the track at the height `y`: a box of lines toward the click; a click on the thumb
    /// moves nothing.
    pub fn paged(&self, offset: i64, y: i64) -> i64 {
        let (_, top, _, size) = self.thumb(offset);
        if y < top {
            self.clamped(offset - self.area.3)
        } else if y > top + size {
            self.clamped(offset + self.area.3)
        } else {
            offset
        }
    }
}

/// How a field edits a constant in its box (notation 2.7, "Editing in its box"), in hundredths: from its left edge to
/// where its text starts, and from where its text ends to its right edge; the bar on the left of a text, 0 for another;
/// the ink of its outline and of that bar; whether its text is on lines, enlarged (2.7, "Size"); and whether it stands
/// against the right edge, as a number in an enlarged array, else after the lead; and whether its left side is rounded,
/// as that of a number, as wide as the lead.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct InBox {
    pub lead: i64,
    pub trail: i64,
    pub bar: i64,
    #[cfg_attr(feature = "serde", serde(with = "crate::shape::serial::token"))]
    pub token: Token,
    pub lines: bool,
    pub right: bool,
    pub rounded: bool,
}

/// An element shown of an enlarged array.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ElementBox {
    /// Its line in the box, in hundredths.
    pub area: Area,
    /// As the file writes it, for its field; empty above `LITERAL_BYTES`.
    pub literal: String,
    /// What a double-click on it does, by its shape (notation 2.7).
    pub opening: Opening,
}

/// The terminal that a named constant goes back onto (notation 2.7, "Moving"): the input of a node that holds the constant
/// alone, when the text names the constant nowhere else, for a constant of no size whose name nobody chose.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Home {
    /// The input that reads it, as `input.set_constant` takes it as `to`.
    pub to: String,
    /// Where its box would be, written on that input, in hundredths.
    pub area: Area,
    /// The arm that shows that input, as [`Group::within`]: a constant goes back onto a terminal that shows.
    #[cfg_attr(feature = "serde", serde(default))]
    pub within: Option<usize>,
}

/// What a double-click on a constant does, by the shape that says its type (notation 2.7, the table of constants).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Opening {
    /// A number, a duration, a text, an array, a hole, a construction folded: a field in place.
    #[default]
    Field,
    /// A boolean, which changes: the value that it has.
    Toggle(bool),
    /// An enumeration, an error category, `none`, a function reference: the list of its values.
    List,
}

/// A drawing: what it draws, in the order of drawing, and its extent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Drawing {
    /// `data-function`.
    pub function: String,
    pub width: i64,
    pub height: i64,
    /// The frame of the function and its terminals.
    pub loose: Vec<Shape>,
    pub groups: Vec<Group>,
    /// The icons that the shapes show, each once.
    pub icons: Vec<IconDrawing>,
    /// The outlines of blocks that the shapes show (`Shape::Outline`), each once.
    #[cfg_attr(feature = "serde", serde(default))]
    pub outlines: Vec<Vec<(i64, i64)>>,
    /// Where each node is, by the key that follows it across a change of the file (notation 2.1): for the glide of
    /// the canvas, and the figure of stability. Not in the SVG.
    pub placed: Vec<Placed>,
    /// What the checker of the rules of routing needs of each body (notation 2.2). Not in the SVG.
    pub bodies: Vec<BodyDrawn>,
    /// The waits for a label of a body around (`after: #close`, R-17), which no wire shows. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub waits_outside: Vec<WaitOutside>,
    /// What the routes of each body were made from, by body, so that the preview of a drag routes them again
    /// (architecture 12.4). Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub routing: Vec<crate::routing::Routing>,
    /// The marks of diagnostics, drawn over everything else, each in a `<g data-code>` (`docs/cli.md`, 7.2).
    pub marks: Vec<Mark>,
    /// A function that is not drawn: its frame and its diagnostics only, `data-drawn="false"` (`docs/cli.md`, 7.2).
    pub undrawn: bool,
    /// The arms drawn in tabs, and their tabs; none when every arm is unfolded (notation 5.2).
    pub arms: Vec<ArmOf>,
    pub tabs: Vec<Tab>,
    /// The tooltips of the terminals. Not in the SVG.
    pub hints: Vec<Hint>,
    /// The terminals where a wire starts or ends, for the wiring of the editor. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub ports: Vec<Port>,
    /// The types of the ports, as the language writes them, and what the rule of fit reads of each (spec 3.3, 3.4), by
    /// [`Port::ty`]. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub types: Vec<String>,
    #[cfg_attr(feature = "serde", serde(default))]
    pub type_keys: Vec<labcraft_types::FitKey>,
    /// The fields of each type of [`Drawing::types`] that is a struct, as `check` lists them (notation 2.7, "A field of a
    /// struct"): what a wire of that struct offers where it does not fit. Empty for another type. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub fields: Vec<Vec<FieldOf>>,
    /// The values of the notation it was drawn with (notation 10), which the SVG and the canvas paint it with.
    pub style: std::sync::Arc<crate::style::Style>,
    /// Drawn in the mode of color by type (notation 4.3): the SVG then defines the tokens of the families too.
    #[cfg_attr(feature = "serde", serde(default))]
    pub by_type: bool,
    /// What drawing found to say about the file, its warnings (`LC7005`), with no file name: the caller gives it. Not
    /// in the SVG.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub warnings: Vec<labcraft_types::Diagnostic>,
    /// What a trace needs of it: its nodes for the reader, where each wire takes its value from (notation 6.1). Not in
    /// the SVG, nor sent to the web viewer, which shows no trace in M0 (architecture 11.5).
    #[cfg_attr(feature = "serde", serde(skip))]
    pub trace: crate::values::TracePlan,
    /// The block of the function, alone, as its callers see it, for the view `Block` (ide.md 3). Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub block: Option<Box<crate::own::OwnBlock>>,
    /// The elements of the panel of the function, for the view `Panel` (ide.md 3): empty for a function without one; also on
    /// the picture of a function that does not draw. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub panel: Option<Vec<crate::panel::Element>>,
    /// The inputs of the function, with [`Drawing::panel`], from the file as it was checked: the field `default` of a control
    /// that shows one (ide.md 3). Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub panel_inputs: Vec<crate::panel::Input>,
    /// A bug of the tool left the view `Panel` without the panel of the function, which `Problems` says (`LC0099`). Not in
    /// the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub panel_failed: bool,
    /// What the function can name where an element is named (spec 10.1): the elements of its panel, in their order, then
    /// its element parameters, in the order of its signature. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub nameable: Vec<Nameable>,
    /// The names that the `use` lines of its file bind, the first segment of each (`a` for `use a.b`), which no value can
    /// take (R-1). Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub imported: BTreeSet<String>,
    /// The types of its library whose name no value can take (R-1): neither an opaque type nor an alias of one. Not in the
    /// SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub refused_types: BTreeSet<String>,
    /// The names that the lines of the function bind, in every body, and that no port and no node of the drawing has: a new
    /// name for a value (`d = k`) that no input reads, the names of a line with an error, the label of a line that has a name
    /// too. A value or a label of one of these names is refused (`name.taken`). Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub unshown_names: BTreeSet<String>,
    /// The inputs that name an element (spec 10.1): the argument of each element parameter of a call, and the element of
    /// each `ui.get` and `ui.set`, which `input.set_element` writes. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub element_inputs: Vec<ElementInput>,
    /// By [`ElementInput::fits`], once for each type of parameter: by [`Drawing::nameable`], whether that one is of the type,
    /// and of a kind that shows it (`LC5024`). Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub element_fits: Vec<Vec<bool>>,
}

/// An element that the function can name (spec 10.1): an element of its panel, or one of its element parameters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Nameable {
    pub name: String,
    /// Its type as the language writes it; empty when nothing gives it one yet (spec 10, rule 4).
    pub ty: String,
    /// Its kind (`button`); empty for an element parameter.
    pub kind: String,
    /// A control of the panel, which an `events` can wait on as an element parameter can (spec 6.5); false for an
    /// indicator and for an element parameter.
    #[cfg_attr(feature = "serde", serde(default))]
    pub control: bool,
    /// An element of the panel with the name of an input or an output of the function: read once as the call starts, or
    /// written by the function, so that no `events` waits on it (R-23).
    #[cfg_attr(feature = "serde", serde(default))]
    pub in_signature: bool,
    /// A `button` whose every event is `true` (`latched`, `released`; spec 6.5): an arm on it has no value to bind. A
    /// `held` one sends `true` at the press and `false` at the release.
    #[cfg_attr(feature = "serde", serde(default))]
    pub press: bool,
}

impl Nameable {
    /// Whether an `events` can wait on it (spec 6.5, R-23): a control of the panel that is no input of the function, or an
    /// element parameter.
    pub fn is_source(&self) -> bool {
        self.kind.is_empty() || (self.control && !self.in_signature)
    }
}

/// An element dragged from the view `Panel` onto the diagram of its function (notation 2.6): the payload that the panel gives
/// and the canvas takes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DraggedElement {
    /// [`Drawing::function`] of the drawing that has the panel.
    pub function: String,
    /// Its name, one of [`Drawing::nameable`].
    pub element: String,
}

/// An input that names an element (spec 10.1): what a list of the elements opens on (notation 2.6).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ElementInput {
    /// As `input.set_element` names it: `r.stop`, `p.element`.
    pub to: String,
    /// Its node, by its index in [`Drawing::placed`].
    pub placed: usize,
    /// Its terminal, by its index in [`Drawing::ports`]: the argument of an element parameter; none for a `ui.get` or a
    /// `ui.set`, which name their element under their block.
    pub port: Option<usize>,
    /// The element that it names; empty for a hole, a missing argument, or what names no element.
    pub named: String,
    /// The type of the parameter as the language writes it (`element bool` takes `bool`); empty for `ui.get` and
    /// `ui.set`, and when `check` does not know it.
    pub ty: String,
    /// Which of [`Drawing::nameable`] fit, by its index in [`Drawing::element_fits`], shared by the inputs of one type; none
    /// when every one does, for a `ui.get` or a `ui.set`.
    pub fits: Option<usize>,
}

impl Placed {
    /// The corner that its `node … at` entry places (spec 11), in hundredths, in the drawing: that of its box, but for a
    /// structure whose frame grew above it or left of it.
    pub fn corner(&self) -> (i64, i64) {
        (self.x + self.back, self.y + self.over)
    }

    /// How far its box reaches from that corner, right and down: what its `frame … size` entry gives (spec 11).
    pub fn size_from_corner(&self) -> (i64, i64) {
        (self.width - self.back, self.height - self.over)
    }
}

impl Drawing {
    /// Its ports but the latent `after:` (notation 2.7), which come last: those that a click, the focus and AccessKit
    /// reach. An index into them is an index into [`Drawing::ports`].
    pub fn real_ports(&self) -> &[Port] {
        let real = self.ports.partition_point(|port| !port.latent);
        self.ports.get(..real).unwrap_or_default()
    }

    /// The latent `after:` of the node `placed`, by its index in [`Drawing::ports`]: where an `after:` would stand on a
    /// call that has none (notation 2.7). The latent ones go by node.
    pub fn latent_order_of(&self, placed: usize) -> Option<usize> {
        let first = self.real_ports().len();
        let latent = self.ports.get(first..)?;
        latent.binary_search_by_key(&Some(placed), |port| port.placed).ok().map(|at| first + at)
    }

    /// Where a node is in its frame, in hundredths, as its `node … at` entry would write it (spec 11): what a move by
    /// `[dx, dy]` of a node placed automatically starts from (architecture 12.3).
    pub fn in_frame(&self, placed: usize) -> Option<(i64, i64)> {
        self.in_frame_of(placed, self.placed.get(placed)?.body)
    }

    /// Where a node would be in the frame of `body`, in hundredths from its origin: [`Drawing::in_frame`] for a node that
    /// goes into another frame (notation 2.4).
    pub fn in_frame_of(&self, placed: usize, body: usize) -> Option<(i64, i64)> {
        let node = self.placed.get(placed)?;
        let body = self.bodies.get(body)?;
        let (x, y) = node.corner();
        Some((x - body.origin.0, y - body.origin.1))
    }

    /// Whether `body` binds `name`, and so hides an outer value of that name (R-3): by a terminal where a value starts, among the ports
    /// `named`, which bear the name as the caller compares it, or by a line that draws no node ([`BodyDrawn::undrawn_names`]). A notch
    /// binds nothing: it stands for a value of a body around.
    pub fn binds<'p>(&self, body: usize, name: &str, named: impl IntoIterator<Item = &'p Port>) -> bool {
        named.into_iter().any(|port| port.body == body && !port.input && !port.notch)
            || self.bodies.get(body).is_some_and(|found| found.undrawn_names.contains_key(name))
    }

    /// Whether the body `inner` is `outer` or lies within it, by the structures that hold it: a value of `outer` is seen
    /// there (spec 6). Bodies by their index in [`Drawing::bodies`].
    pub fn body_within(&self, inner: usize, outer: usize) -> bool {
        let mut at = inner;
        for _ in 0..=self.bodies.len() {
            if at == outer {
                return true;
            }
            let Some(owner) = self.bodies.get(at).and_then(|found| found.owner).and_then(|owner| self.placed.get(owner)) else {
                return false;
            };
            at = owner.body;
        }
        false
    }
}

/// A node that waits for a label of a body around its own.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WaitOutside {
    /// The node that waits, and the one that bears the label, by their index in [`Drawing::placed`].
    pub waiter: usize,
    pub waited: usize,
    /// The label, as a wire from it is named: `#close`.
    pub label: String,
}

/// The mark of a diagnostic: what shows where it is, and its code.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Mark {
    pub code: String,
    pub shapes: Vec<Shape>,
    /// As [`Group::within`]: a diagnostic of two arms in tabs has a mark in each.
    #[cfg_attr(feature = "serde", serde(default))]
    pub within: Option<usize>,
    /// The nodes that it outlines, by their index in [`Drawing::placed`].
    #[cfg_attr(feature = "serde", serde(default))]
    pub nodes: Vec<usize>,
    /// The arm in tabs whose `yield` is at fault, by its index in [`Drawing::arms`]: the mark is on its structure, outside of it.
    #[cfg_attr(feature = "serde", serde(default))]
    pub yields: Option<usize>,
}

/// A body drawn: the height of its main error chain, whether its file places a node of it, and its frame (`x`, `y`,
/// width, height), which the function has without drawing it (notation 5).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BodyDrawn {
    pub axis: Option<i64>,
    pub from_file: bool,
    pub frame: (i64, i64, i64, i64),
    /// The height of the header at the top of its frame, in hundredths: the title of a loop or a `for`, the patterns of
    /// an arm, which belong to the structure and not to its body (notation 2.6).
    #[cfg_attr(feature = "serde", serde(default))]
    pub header: i64,
    /// For the frame of the function, the size its content needs from its origin, whatever `frame size` (spec 11): the
    /// least that a resize writes; in hundredths, none for another frame.
    #[cfg_attr(feature = "serde", serde(default))]
    pub least: Option<(i64, i64)>,
    /// For the frame of the function, the size that `frame size` fixes (spec 11), in hundredths: what the editor marks
    /// (notation 2.4); none otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub size: Option<(i64, i64)>,
    /// The origin of the coordinates of `layout` in its frame (spec 11), in the coordinates of the drawing.
    #[cfg_attr(feature = "serde", serde(default))]
    pub origin: (i64, i64),
    /// The structure that holds it, by its index in [`Drawing::placed`]; none for the body of the function.
    #[cfg_attr(feature = "serde", serde(default))]
    pub owner: Option<usize>,
    /// Whether it is the body of a `loop` or a `for`, out of which a value goes only by a `collect` or a carry.
    #[cfg_attr(feature = "serde", serde(default))]
    pub looping: bool,
    /// Whether it is the body of a `for`, whose default way out is a `collect` (notation 2.6).
    #[cfg_attr(feature = "serde", serde(default))]
    pub each: bool,
    /// Whether it is the body of a `for parallel`, which takes no carry (spec 6.2).
    #[cfg_attr(feature = "serde", serde(default))]
    pub parallel: bool,
    /// Whether it is the body of a `loop continue_on_error` (spec 6.3).
    #[cfg_attr(feature = "serde", serde(default))]
    pub continue_on_error: bool,
    /// Whether it is an arm of an `events` (spec 6.5), which its source names (commands.md 9.2).
    #[cfg_attr(feature = "serde", serde(default))]
    pub events: bool,
    /// Whether it is an arm of a `handle` (spec 7.3), whose arm `_` binds its error or not (#828).
    #[cfg_attr(feature = "serde", serde(default))]
    pub handle: bool,
    /// For an arm, its patterns as the text writes them and a command names the arm (`true`, `_`, `1, 3..=5`); empty for
    /// another body.
    #[cfg_attr(feature = "serde", serde(default))]
    pub arm: String,
    /// The names that its lines bind without drawing a node: a second name of a wire (`d = w`), a field read (`k = step.low`), an
    /// output of the function that a wire reaches (`err = e1`). No terminal gives these values, which hide an outer one (R-3):
    /// [`Drawing::binds`] asks for a terminal and for these names. With each, what its notch shows where a structure reads it: what the
    /// line reads (`w`, `step.low`), empty when that has no value, and the unit.
    #[cfg_attr(feature = "serde", serde(default))]
    pub undrawn_names: BTreeMap<String, (String, Option<String>)>,
    /// The blocks and the labels of its nodes (x, y, width, height), from its origin, in hundredths: what the free corner
    /// of a wire with waypoints goes round (notation 2.2, #685), which [`crate::Walls`] reads. Kept for a body of any size,
    /// whose routing the drawing may not keep (`PREVIEW_WORK`). Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub walls: Vec<Area>,
    /// The ways that its wires take round the block of an output off its default side (spec 11.2), from its origin,
    /// in hundredths: each from the terminal to where the routing takes the wire on, on the right edge of the block, which
    /// [`crate::leaving`] reads. Kept for a body of any size, as `walls`. Not in the SVG.
    #[cfg_attr(feature = "serde", serde(default))]
    pub leaves: Vec<Vec<(i64, i64)>>,
}

/// A node placed: the top-left corner of its block, its size, and its place in the columns of its body.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Placed {
    pub key: String,
    /// For a construction whose fields are all constants, whether it is drawn folded, or unfolded into its block by
    /// [`crate::ViewState::unfolded`] (notation 3.1): "Unfold" or "Fold" of its menu. None for another node, and in an
    /// exported image, which folds none.
    #[cfg_attr(feature = "serde", serde(default))]
    pub folded: Option<bool>,
    /// Whether it is a construction with a hole in a field, in an array of it either: once shown, the viewer keeps it as its
    /// block when the hole is filled, until "Fold" (notation 3.1).
    #[cfg_attr(feature = "serde", serde(default))]
    pub has_a_hole: bool,
    pub x: i64,
    pub y: i64,
    pub width: i64,
    pub height: i64,
    pub column: u32,
    pub rank: u32,
    /// The body that holds it, by its index in the graph.
    pub body: usize,
    /// The bodies of a structure, by their index in the graph: one, or one per arm, in the order of its arms. Empty for
    /// another node.
    pub holds: Vec<usize>,
    /// As an editing command names it (commands.md 9.2), for the selection of the window: its label or the name of its
    /// line, `#close`, `dmm`; `@N`, the line where it starts, for a node that has neither, or whose name another line has;
    /// empty when the file does not say that line.
    pub name: String,
    /// Its label, `#close`, which a named constant has beside its name; empty when the file gives it none.
    #[cfg_attr(feature = "serde", serde(default))]
    pub label: String,
    /// Where that label is drawn (notation 3.1): what a double-click renames. None without one.
    #[cfg_attr(feature = "serde", serde(default))]
    pub label_box: Option<Area>,
    /// Where the name of its value is drawn, for a named constant or a folded construction that shows it. None for another
    /// node, whose values have their names on their wires.
    #[cfg_attr(feature = "serde", serde(default))]
    pub name_box: Option<Area>,
    /// Where the name of its element is drawn, under a node of `ui` (notation 3.2): a double-click there is one on its face.
    /// None for another node, and in standard view.
    #[cfg_attr(feature = "serde", serde(default))]
    pub element_box: Option<Area>,
    /// The line of the file where it starts, from 1, which the `Text` view highlights when it is selected (notation
    /// 2.5); 0 when the file does not say.
    pub line: u32,
    /// Where its `node … at` entry fixes it, in hundredths, from the top-left corner of its frame (spec 11); none for a
    /// node placed automatically.
    pub at: Option<(i64, i64)>,
    /// The view that its entry of `layout` writes, `standard` or `compact` (spec 11); empty when it writes none.
    #[cfg_attr(feature = "serde", serde(default))]
    pub view: String,
    /// How far the frame of a structure rises above the corner that its entry places (its box starts that much higher):
    /// a loop, or a `match` or a `handle` in tabs, whose body grows upward (`Sized::over`); in hundredths, 0 otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub over: i64,
    /// How far the frame of a structure grows left of the corner that its entry places (its box starts that much further
    /// left): one whose body holds a node or a waypoint left of its origin (`Sized::back`); in hundredths, 0 otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub back: i64,
    /// For a structure, the size its content needs from the corner its entry places (its box less `over` and `back`),
    /// whatever its `frame … size` entry (spec 11): the least that a resize writes; in hundredths, (0, 0) for another
    /// node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub least: (i64, i64),
    /// For a structure, the size that its `frame … size` entry fixes (spec 11), in hundredths: what the editor marks
    /// (notation 2.4); none for a structure of automatic size and for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub size: Option<(i64, i64)>,
    /// For a call in compact view to a function that the check holds, the file of that function as `check` shows it:
    /// what `block.set_terminal` writes when a terminal of its block is moved (notation 2.4). Empty otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub callee: String,
    /// For a call to a function of the project, of a library shipped with LabCraft or of one of `dependencies`, in any view, the name of that function:
    /// what a double click on the body of the node, or "Go to definition", shows in a tab (notation 2.6). Empty for a
    /// primitive, a function of another library and another node. Unlike [`Placed::callee`], its file, given in compact view
    /// only, this is the name that `view.functions` lists.
    #[cfg_attr(feature = "serde", serde(default))]
    pub opens: String,
    /// What the node is, in a word or two, for the title of its menu (notation 2.6): what a call calls, as the text writes it
    /// (`scpi.query_f64`, `ui.get`), the keyword of a structure (`loop`), the type that a construction gives (`Limits`,
    /// `Mode.Fast`), the name of a named constant.
    #[cfg_attr(feature = "serde", serde(default))]
    pub what: String,
    /// Whether it is a call, to a primitive too.
    #[cfg_attr(feature = "serde", serde(default))]
    pub calls: bool,
    /// For a named constant, its value as the file writes it, escapes kept: what the field of a double-click on its pill
    /// opens with, which `constant.set` writes (notation 2.6). Empty for another node, a construction folded, and a value
    /// above `LITERAL_BYTES`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub literal: String,
    /// For a named constant, where its value is drawn, its whole box (notation 2.7). None for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub constant: Option<Area>,
    /// How a field edits that value in its box; None for another node, and for what a field does not edit there.
    #[cfg_attr(feature = "serde", serde(default))]
    pub in_box: Option<InBox>,
    /// What a double-click on that box does, by its shape; [`Opening::Field`] for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub opening: Opening,
    /// For a named constant that is a text or an array, its size: the one that its `node … at` entry writes, or the one
    /// it is drawn at, which its corner enlarges (notation 2.7, "Size"), in hundredths; none for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub box_size: Option<(i64, i64)>,
    /// For a named constant that is an array enlarged, each element shown and how many it has: a double-click on one
    /// edits it, `+` adds one (notation 2.7, "Size"); none for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub array: Option<ArrayBox>,
    /// For a named constant that a drag brings back onto its terminal (notation 2.7, "Moving"), that terminal and the box it
    /// would have there; none for a constant that an open wire leaves, and for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub home: Option<Home>,
    /// For a named constant or a folded construction, how many places of the text name it: an input, an array, a `yield`, an
    /// `after:`, a line that gives it a second name, each read of that name, and its own line when that line binds an output of
    /// the function. An open wire, which `open_wire` tells, does not count. 0 for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub times_named: usize,
    /// For a named constant or a folded construction, whether an open wire of `layout` starts from its name (spec 11), also when
    /// several bodies bind that name: the wire would go with the constant. False for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub open_wire: bool,
    /// For an `errors.make` or an `errors.raise_if` that a command names, its category, which a double-click opens the list
    /// of (notation 2.7); none for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub category: Option<CategoryBox>,
    /// For a variadic call or an array in compact view, what `input.add_value` takes as `to`: the variadic parameter
    /// (`e3.errs`) or the array (`k`). Its bottom edge then adds and removes values (notation 2.6). Empty otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub values: String,
    /// The places of its block that the lines of the section of its function hold, by side (`top`, `left`, `right`,
    /// `bottom`) and place: a terminal moved by hand cannot take them (notation 2.4). Empty otherwise.
    #[cfg_attr(feature = "serde", serde(default))]
    pub held: Vec<(String, u32)>,
    /// How far the outline of its block reaches outside its box, by its pieces (spec 11.4): on the left, the right, the
    /// top and the bottom, in hundredths. The marks around a block go around them (notation 3.2).
    #[cfg_attr(feature = "serde", serde(default))]
    pub reach: (i64, i64, i64, i64),
    /// Room reserved above the block for top pills and wire lanes (notation 3.2), in hundredths.
    #[cfg_attr(feature = "serde", serde(default))]
    pub above: i64,
    /// Room reserved below the block for bottom pills and wire lanes (notation 3.2), in hundredths.
    #[cfg_attr(feature = "serde", serde(default))]
    pub below: i64,
    /// For a call, the type variables of the function it calls (`T`), in order: "Type…" of its block asks for one type
    /// each (notation 2.6, commands.md 9.10). Empty for a function that is not generic, and for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub generics: Vec<String>,
    /// For a call, the type arguments that it writes (`f64[A]` of `queue.new<f64[A]>`), which "Remove the types" takes
    /// away. Empty when it writes none, and for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub types: Vec<String>,
    /// A `core.with_unit` or a `core.unitless`, whose glyph shows its unit, or a hole without one: a double-click on it
    /// opens the list of the units (notation 2.7). False for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub unit_glyph: bool,
    /// A node of [`Placed::unit_glyph`] whose call gives its unit, which its glyph shows: one inserted from a wire that
    /// wrote it gets no list of the units (notation 2.7, #833). False for another node.
    #[cfg_attr(feature = "serde", serde(default))]
    pub unit_written: bool,
    /// Its plain rectangle below the coarse zoom (notation 7): a compact block in the colours of its body and its
    /// outline, another node in [`COARSE_NODE`].
    #[cfg_attr(feature = "serde", serde(default = "coarse_node"))]
    pub coarse: Paint,
}

/// What a node drawn without [`Placed::coarse`] is painted with.
#[cfg(feature = "serde")]
fn coarse_node() -> Paint {
    COARSE_NODE
}

/// The token of a run of text, from its ink (notation 2.3).
pub fn token_of(ink: Ink, text: Token) -> Token {
    match ink {
        Ink::Text => text,
        Ink::Invalid => "mark.invalid",
    }
}
