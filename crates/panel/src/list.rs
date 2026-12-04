//! The display list of a widget (`docs/architecture.md`, 13.4): what to draw, in data, each colour a token of the theme
//! (notation 8), never an egui call. Coordinates are in the units of the canvas (spec 11), from the top-left corner of
//! the box of the element, y pointing down.

/// A token of the theme (notation 8).
pub type Token = &'static str;

/// A point of the box of an element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: f32,
    pub y: f32,
}

pub const fn point(x: f32, y: f32) -> Point {
    Point { x, y }
}

/// A rectangle of the box of an element: its top-left corner and its size.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Area {
    pub fn center(self) -> Point {
        point(self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

pub const fn area(x: f32, y: f32, width: f32, height: f32) -> Area {
    Area { x, y, width, height }
}

/// A line drawn: its colour and its width.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub token: Token,
    pub width: f32,
}

pub const fn stroke(token: Token, width: f32) -> Stroke {
    Stroke { token, width }
}

/// Where a text is placed on its anchor, across.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    /// The anchor is the start of the text.
    Start,
    /// The anchor is the middle of the text.
    Middle,
    /// The anchor is the end of the text.
    End,
}

/// One thing to draw.
#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Rect {
        area: Area,
        radius: f32,
        fill: Option<Token>,
        stroke: Option<Stroke>,
    },
    Circle {
        center: Point,
        radius: f32,
        fill: Option<Token>,
        stroke: Option<Stroke>,
    },
    Line {
        from: Point,
        to: Point,
        stroke: Stroke,
    },
    Polyline {
        points: Vec<Point>,
        stroke: Stroke,
    },
    /// One line of text, its anchor on the middle of its height, cut with `…` at `width`; with `caret`, a caret after it,
    /// where a value is being typed.
    Text {
        anchor: Point,
        align: Align,
        size: f32,
        token: Token,
        text: String,
        width: f32,
        caret: bool,
    },
}
