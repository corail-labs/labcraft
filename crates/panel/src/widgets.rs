//! The widgets of the kinds (spec 10): each turns an element and its value into a display list. A kind that the table does
//! not hold is a plain box with its name and its value (architecture 13.2).

use labcraft_types::panel::{Press, Widget};

use crate::Element;
use crate::list::{Align, Area, Point, Shape, Stroke, Token, area, point, stroke};
use crate::{plot, value};

/// The height of the label over the widget of an element, and the room under it.
pub const LABEL: f32 = 18.0;
/// The size of the text of a label, and of a value.
pub const LABEL_SIZE: f32 = 12.0;
pub const VALUE_SIZE: f32 = 14.0;
/// The room between the edge of a field and its text.
const PAD: f32 = 6.0;
/// The width of the arrows of a `numeric` control, at the end of its field.
pub const ARROWS: f32 = 16.0;
/// The track of a `switch`.
const TRACK: (f32, f32) = (36.0, 20.0);
/// The radius of a `led`.
const LED: f32 = 9.0;

/// How an element is shown this frame, besides its value: what the gestures of the user do to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look<'a> {
    /// It has the focus of the keyboard.
    pub focused: bool,
    /// A `button` held down by the user.
    pub held: bool,
    /// The text typed into a `numeric` or a `text_box`, not entered yet.
    pub typed: Option<&'a str>,
}

/// The display list of an element, in the box of its size: drawn by the widget that the table of the kinds names, or as a
/// plain box for a kind that the table does not hold, or whose widget is not written yet (step 4c of 0.6.0).
pub fn display_list(element: &Element, look: Look<'_>) -> Vec<Shape> {
    let size = (element.place.size.width as f32, element.place.size.height as f32);
    match element.widget() {
        Some(Widget::Numeric) => field(element, look, size, Align::End),
        Some(Widget::TextBox) => field(element, look, size, Align::Start),
        Some(Widget::Button) => button(element, look, size),
        Some(Widget::Switch) => switch(element, look, size),
        Some(Widget::Led) => led(element, size),
        Some(Widget::Chart) => plot::chart(element, size),
        Some(Widget::Graph) => plot::graph(element, size),
        Some(Widget::Dropdown | Widget::Error) | None => other(element, size),
    }
}

/// The text of the label of an element, on the first line of its box.
pub(crate) fn label(element: &Element, width: f32) -> Shape {
    text(point(0.0, LABEL / 2.0 - 1.0), Align::Start, LABEL_SIZE, "panel.label", element.label(), width)
}

/// One line of text of a widget, cut at `width`.
pub(crate) fn text(anchor: Point, align: Align, size: f32, token: Token, text: &str, width: f32) -> Shape {
    Shape::Text { anchor, align, size, token, text: text.to_owned(), width: width.max(0.0), caret: false }
}

/// Where the widget of an element is, under its label.
pub(crate) fn under_label(width: f32, height: f32) -> Area {
    area(0.0, LABEL, width, (height - LABEL).max(1.0))
}

/// The ring of the focus around an area.
fn focus(around: Area, radius: f32) -> Shape {
    let ring = area(around.x - 2.0, around.y - 2.0, around.width + 4.0, around.height + 4.0);
    Shape::Rect { area: ring, radius: radius + 2.0, fill: None, stroke: Some(stroke("select.stroke", 2.0)) }
}

/// A `numeric` or a `text_box`: its label, then its field, with an outline for a control and none for an indicator; a
/// `numeric` control has its arrows at the end of its field.
fn field(element: &Element, look: Look<'_>, (width, height): (f32, f32), align: Align) -> Vec<Shape> {
    let mut shapes = vec![label(element, width)];
    let boxed = under_label(width, height);
    let arrows = element.control && element.widget() == Some(Widget::Numeric);
    let (fill, outline) = if element.control { ("panel.field", Some(stroke("panel.field.stroke", 1.0))) } else { ("panel.readout", None) };
    shapes.push(Shape::Rect { area: boxed, radius: 4.0, fill: Some(fill), stroke: outline });
    let room = boxed.width - 2.0 * PAD - if arrows { ARROWS + PAD } else { 0.0 };
    let middle = boxed.center().y;
    let start = point(boxed.x + PAD, middle);
    // A value being typed starts where the user types it, at the start of the field.
    let (shown, anchor, align, caret) = match look.typed {
        Some(typed) => (typed.to_owned(), start, Align::Start, true),
        None => {
            let shown = element.value.as_ref().map(value::text).unwrap_or_default();
            let anchor = if align == Align::End { point(start.x + room, middle) } else { start };
            (shown, anchor, align, false)
        }
    };
    shapes.push(Shape::Text { anchor, align, size: VALUE_SIZE, token: "panel.text", text: shown, width: room.max(0.0), caret });
    if arrows {
        let x = boxed.x + boxed.width - ARROWS / 2.0 - 2.0;
        let arrow = |dy: f32| {
            let tip = middle + dy * 7.0;
            let base = middle + dy * 3.0;
            Shape::Polyline { points: vec![point(x - 4.0, base), point(x, tip), point(x + 4.0, base)], stroke: stroke("panel.label", 1.5) }
        };
        shapes.push(Shape::Line {
            from: point(boxed.x + boxed.width - ARROWS - 2.0, boxed.y + 4.0),
            to: point(boxed.x + boxed.width - ARROWS - 2.0, boxed.y + boxed.height - 4.0),
            stroke: stroke("panel.field.stroke", 1.0),
        });
        shapes.push(arrow(-1.0));
        shapes.push(arrow(1.0));
    }
    if look.focused {
        shapes.push(focus(boxed, 4.0));
    }
    shapes
}

/// A `button`: its label on it; pressed, held by the user or true for the run, in the colour of what is on.
fn button(element: &Element, look: Look<'_>, (width, height): (f32, f32)) -> Vec<Shape> {
    let pressed = look.held || value::flag(element.value.as_ref());
    let boxed = area(0.0, 0.0, width, height);
    let (fill, ink) = if pressed { ("panel.accent", "panel.accent.text") } else { ("panel.button", "panel.text") };
    let mut shapes = vec![
        Shape::Rect { area: boxed, radius: 6.0, fill: Some(fill), stroke: Some(stroke("panel.field.stroke", 1.0)) },
        text(boxed.center(), Align::Middle, VALUE_SIZE, ink, element.label(), width - 2.0 * PAD),
    ];
    if look.focused {
        shapes.push(focus(boxed, 6.0));
    }
    shapes
}

/// A `switch`: its label, then a track whose knob is at the end when it is on.
fn switch(element: &Element, look: Look<'_>, (width, height): (f32, f32)) -> Vec<Shape> {
    let on = value::flag(element.value.as_ref());
    let below = under_label(width, height);
    let track = area(0.0, below.center().y - TRACK.1 / 2.0, TRACK.0, TRACK.1);
    let radius = TRACK.1 / 2.0;
    let knob = point(if on { TRACK.0 - radius } else { radius }, track.center().y);
    let (fill, outline, knob_fill): (Token, Option<Stroke>, Token) =
        if on { ("panel.accent", None, "panel.accent.text") } else { ("panel.field", Some(stroke("panel.field.stroke", 1.0)), "panel.label") };
    let mut shapes = vec![
        label(element, width),
        Shape::Rect { area: track, radius, fill: Some(fill), stroke: outline },
        Shape::Circle { center: knob, radius: radius - 3.0, fill: Some(knob_fill), stroke: None },
    ];
    if look.focused {
        shapes.push(focus(track, radius));
    }
    shapes
}

/// A `led`: its label, then a light, grey when off and in the colour of what is on when on (notation 3.1); on an
/// enumeration, lit, with the name of its variant beside it.
fn led(element: &Element, (width, height): (f32, f32)) -> Vec<Shape> {
    let below = under_label(width, height);
    let center = point(LED + 2.0, below.center().y);
    let variant = element.value.as_ref().and_then(value::variant);
    let on = variant.is_some() || value::flag(element.value.as_ref());
    let light = if on {
        Shape::Circle { center, radius: LED, fill: Some("panel.accent"), stroke: None }
    } else {
        Shape::Circle { center, radius: LED, fill: Some("panel.off"), stroke: Some(stroke("panel.field.stroke", 1.0)) }
    };
    let mut shapes = vec![label(element, width), light];
    // The name of the variant where there is room for it: at the least width (24), the light alone.
    if let Some(variant) = variant.filter(|_| width > center.x + LED + PAD + 8.0) {
        let x = center.x + LED + PAD;
        shapes.push(text(point(x, center.y), Align::Start, VALUE_SIZE, "panel.text", variant, width - x));
    }
    shapes
}

/// A kind that the table does not hold: its label, then its value in a field of an indicator.
fn other(element: &Element, (width, height): (f32, f32)) -> Vec<Shape> {
    let boxed = under_label(width, height);
    let shown = element.value.as_ref().map(value::text).unwrap_or_default();
    vec![
        label(element, width),
        Shape::Rect { area: boxed, radius: 4.0, fill: Some("panel.readout"), stroke: Some(stroke("panel.field.stroke", 1.0)) },
        text(point(PAD, boxed.center().y), Align::Start, VALUE_SIZE, "panel.text", &shown, boxed.width - 2.0 * PAD),
    ]
}

/// Whether a press of a `button` with these arguments is released by the user (`held`, `released`): a `latched` one has
/// nothing to release (cli.md 6.4).
pub fn takes_a_release(element: &Element) -> bool {
    labcraft_types::panel::press(&element.kind, element.argument("mode")).is_some_and(Press::takes_a_release)
}

/// What an assistive technology reads for an element of this value: its text; for a plot, an image, its last value
/// (ide.md 3).
pub(crate) fn spoken(element: &Element, shown: &serde_json::Value) -> String {
    match element.widget() {
        Some(Widget::Chart) => plot::last_value(shown),
        Some(Widget::Graph) => plot::summary(shown),
        _ => value::text(shown),
    }
}
