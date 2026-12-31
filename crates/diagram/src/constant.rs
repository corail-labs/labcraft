//! The shape of a constant (notation 2.7, "Constants"): it says the type, and its colour doubles it (4.3). The one place
//! that knows it, for every constant and every drawing: written on a terminal, named, the default of an input of the
//! function, the first value of a register. What draws a constant asks [`ConstantBox`] for its size and its shapes.

use labcraft_types::text;

use crate::graph::{Base, Family, Terminal};
use crate::shape::{Detail, InBox, Paint, Run, Shape, Token, WireStyle, token_of};
use crate::size::{HOLE_TOKEN, Text, any_text, cells_in, compact_constant, compact_text, half_cap, medium, small, wire_style, wire_token};
use crate::style;

/// A constant as the drawing needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Constant {
    /// As the text writes it, escapes read (spec 5.1): what a tooltip and a command say of it.
    pub text: String,
    pub form: Form,
}

/// What the shape of a constant says of its type (the table of notation 2.7), with what each shape shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Form {
    /// A boolean: a toggle, without text.
    Toggle(bool),
    /// A number or a duration: its digits and its unit.
    Number { value: String, unit: Option<String> },
    /// A text, its escapes read, without its quotes: the bar says that it is one.
    Text(String),
    /// What one picks in a list: a value of an enumeration, an error category, `none`, a reference to a function.
    List,
    /// An array of constants: its first elements, as [`SHOWN_ELEMENTS`] says, and how many it has.
    Array { first: Vec<String>, count: usize },
    /// The hole `?` (notation 2.5).
    Hole,
    /// A value that has no constant of its own: a construction folded (3.1), the default of a struct.
    Folded,
}

/// The elements of an array that its box can show: more never hold in 8 cells, `1, 2, 3`.
pub const SHOWN_ELEMENTS: usize = 4;

impl Form {
    /// What a double-click on a constant of this shape does (notation 2.7).
    pub fn opening(&self) -> crate::Opening {
        match self {
            Form::Toggle(on) => crate::Opening::Toggle(*on),
            Form::List => crate::Opening::List,
            Form::Number { .. } | Form::Text(_) | Form::Array { .. } | Form::Hole | Form::Folded => crate::Opening::Field,
        }
    }

    /// Whether its corner enlarges it: a text or an array (notation 2.7, "Size").
    pub fn enlarges(&self) -> bool {
        matches!(self, Form::Text(_) | Form::Array { .. })
    }
}

impl Constant {
    pub fn hole() -> Constant {
        Constant { text: labcraft_graph::HOLE.to_owned(), form: Form::Hole }
    }

    /// An empty text, `""`.
    pub fn empty_text() -> Constant {
        Constant { text: "\"\"".to_owned(), form: Form::Text(String::new()) }
    }

    pub fn is_hole(&self) -> bool {
        self.form == Form::Hole
    }
}

/// A text or an array enlarged by hand (notation 2.7): the size that its entry of `layout` writes (spec 11), in
/// hundredths, and what it shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Enlarged {
    pub size: (i64, i64),
    pub content: Content,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    /// The text whole, its escapes read.
    Text(String),
    /// The elements of as many lines as a box may have, [`MOST_LINES`], and how many the array has; each element as the
    /// file writes it, for its field (notation 2.7, "Size").
    /// `element_ty`: the type of an element as the language writes it, empty when `check` does not know it.
    Array { first: Vec<Constant>, count: usize, literals: Vec<String>, element_ty: String },
}

/// Between two lines of an enlarged constant, in hundredths: two steps of the grid of terminals.
pub const LINE: i64 = 1600;
/// The middle of its first line, from its top: that of the terminal of a constant that is not enlarged.
pub const FIRST_LINE: i64 = NODE_HEIGHT / 2;
/// The height of a named constant that is not enlarged (notation 3.1), and the least of an enlarged one: two steps of the
/// grid, so that its terminal, at its middle, is on the grid as those of a block are, and its wires go straight.
pub const NODE_HEIGHT: i64 = 1600;

/// How far below the corner of a named constant whose name is not drawn its box of `height` starts, in hundredths: its
/// middle on that of the node, which is 16 high or as high as the box (notation 2.7). Where a box dragged off its terminal
/// lands, as [`crate::Placed::at`] places the named constant it makes.
pub fn below_corner(height: i64) -> i64 {
    (NODE_HEIGHT.max(height) - height) / 2
}

/// The bar on the left of a text.
const BAR: i64 = 350;
/// The arm of a bracket of an array, and its stroke; the stroke of the line between two brackets.
const BRACKET: i64 = 400;
const BRACKET_WIDTH: i64 = 160;
const BETWEEN_BRACKETS: i64 = 50;
/// The arrow of a list, its width and its height.
const ARROW: (i64, i64) = (600, 400);
/// The sines of 0 to 90 degrees by 15, in ten-thousandths: the round end of a number, within 0.06 of its circle.
const SINES: [i64; 7] = [0, 2_588, 5_000, 7_071, 8_660, 9_659, 10_000];

/// The most lines that an enlarged constant draws, however high its box: what does not hold ends in its last line `…`,
/// so that a size written by hand never costs more than this (notation 2.7).
pub const MOST_LINES: usize = 256;

/// How many of the `count` elements of an array its `most` lines show: all, or all but the last line, which says `…`.
pub fn kept(count: usize, most: usize) -> usize {
    if count > most { most.saturating_sub(1) } else { count }
}

/// Where each element shown of an enlarged array of `count` elements is, its box being `area`: a line each, from its top
/// (notation 2.7, "Size"); when it `scrolls`, every element of its lines, as if the box showed them all.
pub fn element_areas((x, y, width, height): crate::Area, count: usize, scrolls: bool) -> impl Iterator<Item = crate::Area> {
    let most = if scrolls { MOST_LINES } else { lines_in(height) };
    (0..kept(count, most)).map(move |line| (x, y + LINE * line as i64, width, LINE))
}

/// How far from the left of the box of an enlarged array the column of its places goes, which a double-click opens the
/// field of the whole array on (notation 2.7, "Size"): its bracket, then the place of the last of the `kept` elements
/// shown, then a step of the grid, where the elements start.
pub fn places_width(kept: usize) -> i64 {
    let cells = u64::try_from(kept.saturating_sub(1).to_string().len()).unwrap_or(1);
    BRACKET + style::padding() + text::width(cells, small()).unwrap_or(0) + style::grid()
}

/// The `+` under an enlarged array of box `area`, which adds an element (notation 2.7, "Size"): a square of 10, 2 under
/// the left of the box.
pub fn plus_of((x, y, _, height): crate::Area) -> crate::Area {
    (x, y + height + 200, 1000, 1000)
}

/// How many lines an enlarged constant of this height shows, [`MOST_LINES`] at most.
pub fn lines_in(height: i64) -> usize {
    let above = FIRST_LINE - LINE / 2;
    usize::try_from((height.max(NODE_HEIGHT) - above) / LINE).unwrap_or(0).clamp(1, MOST_LINES)
}

/// From the left edge of a number, or of a hole, to its text: its rounded side, as wide as half its height.
fn round() -> i64 {
    (style::constant_height() / 2).max(style::padding())
}

/// How a field edits `constant` in its box, of the family of what it feeds, `enlarged` or not (notation 2.7, "Editing in
/// its box"): a text after its bar, a number after its rounded side, as [`ConstantBox::shapes`] draws them. None for a
/// hole, whose box a field edits as it edits a dot, and for what a field does not edit in its box.
pub fn in_box(constant: &Constant, family: Family, enlarged: bool) -> Option<InBox> {
    let padding = style::padding();
    let (lead, bar, lines, rounded) = match &constant.form {
        Form::Text(_) => (BAR + padding, BAR, enlarged, false),
        Form::Number { .. } => (round(), 0, false, true),
        _ => return None,
    };
    Some(InBox { lead, trail: padding, bar, token: wire_token(family), lines, right: false, rounded })
}

/// How a field edits an element of an enlarged array of `family` in its line, the column of its places `places` wide
/// (notation 2.7, "Size"), as `array_lines` draws it: its text after them, a number against the bracket on its right,
/// as `first`, its first element, says; None when it is neither a text nor a number.
pub fn element_in_box(places: i64, first: Option<&Constant>, family: Family) -> Option<InBox> {
    let right = match first.map(|first| &first.form) {
        Some(Form::Number { .. }) => true,
        Some(Form::Text(_)) => false,
        _ => return None,
    };
    Some(InBox { lead: places, trail: BRACKET + style::padding(), bar: 0, token: wire_token(family), lines: false, right, rounded: false })
}

/// The box of a constant, laid out: its size, then its shapes where it goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConstantBox {
    pub width: i64,
    pub height: i64,
    shown: Shown,
    /// The colour of its family (4.3), the neutral ink without the mode, `mark.invalid` for a hole, `ink.muted` for no default.
    token: Token,
    /// For an array whose elements read wires, which end at its box: how the wire that goes on from it to its terminal is drawn (notation 3.3), on
    /// the fill of the canvas until [`crate::on_ground`] gives it that of its frame.
    goes_on: Option<WireStyle>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Shown {
    Toggle(bool),
    /// Its text, and the bytes of it before its unit.
    Number(Text, usize),
    Text(Text),
    List(Text),
    Array(Text),
    Hole(Text),
    /// The `?` of an input of the function that has no default.
    NoDefault(Text),
    Folded(Text),
    /// An enlarged text or array: its lines; for an array that scrolls, none, and every line it scrolls through in
    /// `rows`, which the window draws (notation 2.7, "Size").
    Lines {
        array: bool,
        lines: Vec<Line>,
        rows: Vec<Line>,
    },
}

/// A line of an enlarged constant: the runs of each of its texts, from the left of the box.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Line {
    texts: Vec<(i64, u32, u64, Vec<Run>)>,
}

impl Line {
    /// Its texts, the left edge of the box at `x`, their capitals centred on `middle`.
    fn shapes(&self, x: i64, middle: i64) -> Vec<Shape> {
        self.texts.iter().map(|(at, size, cells, runs)| runs_at(x + at, middle, *size, *cells, runs)).collect()
    }
}

impl ConstantBox {
    /// The box of the constant of `terminal`, outside it, as [`ConstantBox::of`]; none without a constant.
    pub fn at(terminal: &Terminal) -> Option<ConstantBox> {
        let constant = terminal.constant.as_deref()?;
        let reads = matches!(constant.form, Form::Array { .. }) && !terminal.seldom().in_parts.is_empty();
        let goes_on = reads.then(|| wire_style(terminal.family, "canvas.fill"));
        Some(ConstantBox { goes_on, ..ConstantBox::of(constant, terminal.family) })
    }

    /// The box of `constant`, of the family of what it feeds: a text cut at 12 cells, the others at 8.
    pub fn of(constant: &Constant, family: Family) -> ConstantBox {
        ConstantBox::cut(constant, family, (compact_constant(), compact_constant()))
    }

    /// What stands in the place of the default of an input of the function that has none (notation 2): a `?` as that of a hole, but
    /// in grey and its outline whole, since nothing is wrong there.
    pub fn no_default() -> ConstantBox {
        let text = Text::new(labcraft_graph::HOLE, compact_constant(), medium());
        ConstantBox {
            width: 2 * round() + text.width,
            height: style::constant_height(),
            shown: Shown::NoDefault(text),
            token: "ink.muted",
            goes_on: None,
        }
    }

    /// As [`ConstantBox::of`], but a number whole, as a block in standard view and a named constant show it (notation
    /// 2.7): up to [`any_text`], as any text.
    pub fn whole(constant: &Constant, family: Family) -> ConstantBox {
        ConstantBox::cut(constant, family, (any_text(), compact_constant()))
    }

    /// The box of the category of an error (`io.timeout`), text of the call: whole, up to [`any_text`], since nothing
    /// else on the block says it (notation 2.7).
    pub fn category(constant: &Constant, family: Family) -> ConstantBox {
        ConstantBox::cut(constant, family, (compact_constant(), any_text()))
    }

    /// The box of `constant`, a number cut at `number` cells and what one picks in a list at `list`.
    fn cut(constant: &Constant, family: Family, (number, list): (u64, u64)) -> ConstantBox {
        let height = style::constant_height();
        let round = round();
        let token = if constant.is_hole() { HOLE_TOKEN } else { wire_token(family) };
        let cut = |max: u64| Text::new(&constant.text, max, medium());
        let (width, shown) = match &constant.form {
            Form::Toggle(on) => (2 * height, Shown::Toggle(*on)),
            Form::Number { value, unit } => {
                let text = cut(number);
                let digits = if unit.is_some() { value.len() + 1 } else { usize::MAX };
                (round + text.width + style::padding(), Shown::Number(text, digits))
            }
            Form::Text(inner) => {
                let text = Text::new(inner, compact_text(), medium());
                // An empty text keeps the place of a character.
                let width = text.width.max(text::width(1, medium()).unwrap_or(0));
                (BAR + 2 * style::padding() + width, Shown::Text(text))
            }
            Form::List => {
                let text = cut(list);
                (3 * style::padding() + text.width + ARROW.0, Shown::List(text))
            }
            Form::Array { first, count } => {
                let text = Text::new(&elements(first, *count), u64::MAX, medium());
                (2 * (BRACKET + style::padding()) + text.width, Shown::Array(text))
            }
            Form::Hole => {
                let text = cut(compact_constant());
                (2 * round + text.width, Shown::Hole(text))
            }
            Form::Folded => {
                let text = cut(any_text());
                (2 * style::padding() + text.width, Shown::Folded(text))
            }
        };
        ConstantBox { width, height, shown, token, goes_on: None }
    }

    /// The box of a text or an array enlarged by hand: of its size, 16 each way at the least, its text whole, what does
    /// not hold left to a last line `…`; with `scrolling`, an array whose elements do not all hold draws none of its
    /// lines, which [`ConstantBox::rows`] gives, up to [`MOST_LINES`] (notation 2.7, "Size").
    pub fn enlarged(enlarged: &Enlarged, family: Family, scrolling: bool) -> ConstantBox {
        let (width, height) = (enlarged.size.0.max(NODE_HEIGHT), enlarged.size.1.max(NODE_HEIGHT));
        let most = lines_in(height);
        let token = wire_token(family);
        let (array, lines, rows) = match &enlarged.content {
            Content::Text(text) => (false, text_lines(text, width, most), Vec::new()),
            Content::Array { first, count, .. } => {
                let scrolls = scrolling && most < MOST_LINES && *count > most;
                let lines = array_lines(first, *count, width, if scrolls { MOST_LINES } else { most }, token);
                if scrolls { (true, Vec::new(), lines) } else { (true, lines, Vec::new()) }
            }
        };
        ConstantBox { width, height, shown: Shown::Lines { array, lines, rows }, token, goes_on: None }
    }

    /// For an array that scrolls, each line it scrolls through, its left edge at `x` and its first line on `middle`, as if
    /// the box showed them all from its top; none for another box.
    pub fn rows(&self, x: i64, middle: i64) -> Vec<Vec<Shape>> {
        match &self.shown {
            Shown::Lines { rows, .. } => rows.iter().enumerate().map(|(index, line)| line.shapes(x, middle + LINE * index as i64)).collect(),
            _ => Vec::new(),
        }
    }

    /// Whether it is enlarged, its text or its elements on lines.
    pub fn has_lines(&self) -> bool {
        matches!(self.shown, Shown::Lines { .. })
    }

    /// Where it stands, its left edge at `x` and its terminal at the height `middle`: what the pointer asks.
    pub fn area(&self, x: i64, middle: i64) -> crate::Area {
        (x, self.top(middle), self.width, self.height)
    }

    /// Its shapes, its left edge at `x`: on `middle`, the height of its terminal, which is that of its first line when it
    /// is enlarged.
    pub fn shapes(&self, x: i64, middle: i64) -> Vec<Shape> {
        let top = self.top(middle);
        let (width, height, token) = (self.width, self.height, self.token);
        let rect = |radius: i64, paint: Paint| Shape::Rect { x, y: top, width, height, radius, paint };
        let outlined = Paint::both("pill.fill", token, style::outline());
        let padding = style::padding();
        match &self.shown {
            Shown::Toggle(on) => {
                let (body, knob, at) =
                    if *on { (Paint::both(token, token, style::outline()), "pill.fill", width - height / 2) } else { (outlined, token, height / 2) };
                vec![rect(height / 2, body), Shape::Circle { x: x + at, y: middle, radius: height * 3 / 10, paint: Paint::fill(knob) }]
            }
            Shown::Number(text, digits) => {
                let outline = Shape::Poly { points: rounded_on_its_left(x, top, width, height), closed: true, paint: outlined };
                let start = x + (height / 2).max(padding);
                vec![outline, with_unit(text.at(start, middle, "pill.text"), *digits, token)]
            }
            Shown::Text(text) => vec![rect(0, outlined), bar(x, top, height, token), text.at(x + BAR + padding, middle, "pill.text")],
            Shown::List(text) => {
                let (across, down) = ARROW;
                let right = x + width - padding;
                let arrow = vec![(right - across, middle - down / 2), (right, middle - down / 2), (right - across / 2, middle + down / 2)];
                vec![
                    rect(style::radius(), outlined),
                    text.at(x + padding, middle, "pill.text"),
                    Shape::Poly { points: arrow, closed: true, paint: Paint::fill(token) },
                ]
            }
            Shown::Array(text) => {
                let mut shapes = brackets((x, top), (width, height), token);
                shapes.push(text.at(x + BRACKET + padding, middle, "pill.text"));
                shapes
            }
            Shown::Hole(text) => {
                vec![rect(height / 2, outlined.dashed()), text.at(x + (width - text.width) / 2, middle, token)]
            }
            Shown::NoDefault(text) => vec![rect(height / 2, outlined), text.at(x + (width - text.width) / 2, middle, token)],
            Shown::Folded(text) => vec![rect(style::radius(), outlined), text.at(x + padding, middle, "pill.text")],
            Shown::Lines { array, lines, .. } => {
                let mut shapes =
                    if *array { brackets((x, top), (width, height), token) } else { vec![rect(0, outlined), bar(x, top, height, token)] };
                for (index, line) in lines.iter().enumerate() {
                    shapes.extend(line.shapes(x, middle + LINE * i64::try_from(index).unwrap_or(0)));
                }
                shapes
            }
        }
    }

    /// Its top when the middle of its line, its first when it is enlarged, is at `middle`.
    pub fn top(&self, middle: i64) -> i64 {
        middle - if matches!(self.shown, Shown::Lines { .. }) { FIRST_LINE } else { self.height / 2 }
    }

    /// The line that joins it to its terminal, always, however short: from `from`, on its edge, to `to`. That of an array whose elements read
    /// wires is a wire, which carries the array.
    pub fn lead(&self, from: (i64, i64), to: (i64, i64)) -> Shape {
        let points = vec![from, to];
        match self.goes_on {
            Some(style) => Shape::Wire { points, style },
            None => Shape::Poly { points, closed: false, paint: Paint::stroke(self.token, style::width_data()) },
        }
    }
}

/// How far from the centre of a terminal the line of its constant ends: on its edge, or in the notch of that of an error
/// (notation 4.1), whose left side is hollow.
pub fn lead_end(family: Family) -> i64 {
    let half = style::terminal() / 2;
    if family.base == Base::Error { half / 3 } else { half }
}

/// The first elements of an array that hold whole in 8 cells, then, when there are more, how many it has: `0.1, 0.2, … 12`.
/// A first element that does not hold alone is cut.
fn elements(first: &[String], count: usize) -> String {
    let mut text = String::new();
    let mut shown = 0;
    for element in first {
        let next = if shown == 0 { element.clone() } else { format!("{text}, {element}") };
        if text::cells(&text::shown(&next)) > compact_constant() {
            break;
        }
        (text, shown) = (next, shown + 1);
    }
    match (shown, first.first()) {
        _ if shown == count => text,
        (0, Some(element)) => {
            let cut = text::cut(&text::shown(element), compact_constant()).into_owned();
            if count == 1 { cut } else { format!("{cut} {count}") }
        }
        _ => format!("{text}, \u{2026} {count}"),
    }
}

/// The outline of a number: a half circle on its left, square on its right.
fn rounded_on_its_left(x: i64, y: i64, width: i64, height: i64) -> Vec<(i64, i64)> {
    let radius = height / 2;
    let mut points = vec![(x + width, y), (x + width, y + height)];
    // From the bottom of the half circle to its top, by its left: on integers, the same on every platform.
    let along = |part: usize| SINES.get(part).map_or(0, |sine| (sine * radius + 5_000) / 10_000);
    let quarter = SINES.len() - 1;
    points.extend((0..=quarter).map(|part| (x + radius - along(part), y + radius + along(quarter - part))));
    points.extend((0..quarter).rev().map(|part| (x + radius - along(part), y + radius - along(quarter - part))));
    points
}

fn bar(x: i64, y: i64, height: i64, token: Token) -> Shape {
    Shape::Rect { x, y, width: BAR, height, radius: 0, paint: Paint::fill(token) }
}

/// The ground of an array, a thin line above and below it, and its two brackets.
fn brackets((x, y): (i64, i64), (width, height): (i64, i64), token: Token) -> Vec<Shape> {
    let line = |points: Vec<(i64, i64)>, width: i64| Shape::Poly { points, closed: false, paint: Paint::stroke(token, width) };
    let (right, bottom) = (x + width, y + height);
    let mut shapes = vec![Shape::Rect { x, y, width, height, radius: 0, paint: Paint::fill("pill.fill") }];
    shapes.extend([y, bottom].map(|level| line(vec![(x + BRACKET, level), (right - BRACKET, level)], BETWEEN_BRACKETS)));
    shapes.extend(
        [(x, BRACKET), (right, -BRACKET)]
            .map(|(edge, arm)| line(vec![(edge + arm, y), (edge, y), (edge, bottom), (edge + arm, bottom)], BRACKET_WIDTH)),
    );
    shapes
}

/// The text of a number, what comes after its first `digits` bytes, its unit, in `token`.
fn with_unit(mut text: Shape, digits: usize, token: Token) -> Shape {
    if let Shape::Text { runs, .. } = &mut text
        && let [run] = runs.as_mut_slice()
        && let Some((value, unit)) = run.text.split_at_checked(digits).filter(|(_, unit)| !unit.is_empty())
    {
        *runs = vec![Run { token: run.token, text: value.to_owned() }, Run { token, text: unit.to_owned() }];
    }
    text
}

/// A text of several inks, its capitals centred on `middle` (notation 2.3).
fn runs_at(x: i64, middle: i64, size: u32, cells: u64, runs: &[Run]) -> Shape {
    let width = text::width(cells, size).unwrap_or(0);
    Shape::Text { x, y: middle + half_cap(size), size, width, runs: runs.to_vec(), detail: Detail::Label, ground: None }
}

/// Where the baseline of the first line of an enlarged text is, from the top of its box, each next one [`LINE`] lower:
/// where the box draws it (notation 2.7, "Size"), and so where a field that edits it in its box puts it (#794).
pub fn first_baseline() -> i64 {
    FIRST_LINE + half_cap(medium())
}

/// What does not hold: the last line of an enlarged constant.
fn more(at: i64) -> Line {
    Line { texts: vec![(at, medium(), 1, vec![Run { token: "ink.muted", text: text::ELLIPSIS.to_string() }])] }
}

/// Append `piece` with `token` to `runs`, merging into the last run when the token matches.
fn push_run(runs: &mut Vec<Run>, token: Token, piece: &str) {
    match runs.last_mut() {
        Some(last) if last.token == token => last.text.push_str(piece),
        _ => runs.push(Run { token, text: piece.to_owned() }),
    }
}

/// The lines of a text in a box `width` wide, `most` at most: each line of the text, its break drawn `↵` in the muted ink,
/// and one that does not hold in the box goes on under itself, without that sign. When the text does not hold, the last
/// line keeps what fits before `…` in the muted ink (taking the place of a trailing `↵`).
fn text_lines(text: &str, width: i64, most: usize) -> Vec<Line> {
    let at = BAR + style::padding();
    let room = cells_in(width - at - style::padding(), medium()).max(1);
    let mut lines: Vec<(u64, Vec<Run>)> = vec![(0, Vec::new())];
    let mut last_pieces: Vec<(u64, bool, Vec<Run>)> = Vec::new();
    let mut broken = false;
    for grapheme in text::graphemes(text) {
        let breaks = matches!(grapheme, "\n" | "\r" | "\r\n");
        let shown = text::show(grapheme, u64::MAX);
        let on_last = lines.len() == most;
        let full = lines.last().is_some_and(|(cells, _)| (*cells > 0 || on_last) && cells.saturating_add(shown.cells) > room);
        if broken || full {
            if on_last {
                let mut cells = lines.last().map_or(0, |(cells, _)| *cells);
                if last_pieces.last().is_some_and(|(_, is_break, _)| *is_break)
                    && let Some((piece_cells, _, _)) = last_pieces.pop()
                {
                    cells = cells.saturating_sub(piece_cells);
                }
                let max_before = room.saturating_sub(1);
                while cells > max_before
                    && let Some((piece_cells, _, _)) = last_pieces.pop()
                {
                    cells = cells.saturating_sub(piece_cells);
                }
                let mut runs = Vec::new();
                for (_, _, piece_runs) in last_pieces {
                    for run in piece_runs {
                        push_run(&mut runs, run.token, &run.text);
                    }
                }
                push_run(&mut runs, "ink.muted", &text::ELLIPSIS.to_string());
                if let Some(last) = lines.last_mut() {
                    *last = (cells.saturating_add(1), runs);
                }
                return lines.into_iter().map(|(cells, runs)| Line { texts: vec![(at, medium(), cells, runs)] }).collect();
            }
            lines.push((0, Vec::new()));
            last_pieces.clear();
        }
        broken = breaks;
        let on_last = lines.len() == most;
        let Some((cells, runs)) = lines.last_mut() else { break };
        *cells = cells.saturating_add(shown.cells);
        let mut piece_runs = if on_last { Vec::with_capacity(shown.runs.len()) } else { Vec::new() };
        for (ink, piece) in shown.runs {
            let token = if breaks { "ink.muted" } else { token_of(ink, "pill.text") };
            push_run(runs, token, &piece);
            if on_last {
                push_run(&mut piece_runs, token, &piece);
            }
        }
        if on_last {
            last_pieces.push((shown.cells, breaks, piece_runs));
        }
    }
    lines.into_iter().filter(|(cells, _)| *cells > 0).map(|(cells, runs)| Line { texts: vec![(at, medium(), cells, runs)] }).collect()
}

/// The elements of an array in a box `width` wide, one a line, `most` at most: the place of each in the muted ink, as
/// `array.get` counts, then the element, a number on the right of the box, its unit in `token`.
fn array_lines(first: &[Constant], count: usize, width: i64, most: usize, token: Token) -> Vec<Line> {
    let edge = BRACKET + style::padding();
    let kept = kept(count, most);
    // As wide as the last place shown.
    let at = places_width(kept);
    let room = cells_in(width - at - edge, medium()).max(1);
    let mut lines: Vec<Line> = first
        .iter()
        .take(kept)
        .enumerate()
        .map(|(place, element)| {
            let shown = Text::new(&element.text, room, medium());
            let (start, digits) = match &element.form {
                Form::Number { value, unit } => ((width - edge - shown.width).max(at), if unit.is_some() { value.len() + 1 } else { usize::MAX }),
                _ => (at, usize::MAX),
            };
            let runs = match with_unit(shown.at(0, 0, "pill.text"), digits, token) {
                Shape::Text { runs, .. } => runs,
                _ => Vec::new(),
            };
            let place = place.to_string();
            let cells = text::cells(&place);
            Line { texts: vec![(edge, small(), cells, vec![Run { token: "ink.muted", text: place }]), (start, medium(), shown.shown.cells, runs)] }
        })
        .collect();
    if count > kept {
        lines.push(more(edge));
    }
    lines
}

/// Whether `name` is the one that the editor gives a constant that feeds an input called `base` (notation 2.7, N-14).
pub fn given(name: &str, base: &str) -> bool {
    labcraft_format::numbering_after(name, base).is_some()
}
