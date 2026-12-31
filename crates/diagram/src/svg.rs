//! The SVG of a drawing (`docs/cli.md`, 7.2): the same bytes on every platform and in WASM, numbers in their shortest
//! form with at most two decimals and no exponent, attributes in a fixed order, colours as CSS variables of the tokens.

use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

use crate::shape::{Colour, Corner, Drawing, Group, IconItem, IconShape, Mark, Paint, Pattern, Row, Run, Shape, WireStyle, corners};
use crate::style;
use crate::theme::{TOKENS, variable};
use crate::values::{Bubble, Layer, Overlay};

/// The schema of the attributes, stable under this name (`docs/cli.md`, 4.4).
pub const SCHEMA: &str = "labcraft-diagram/1";
/// Notation 2.3: the font named once, on the root, not embedded.
pub const FONT_FAMILY: &str = "Hack, DejaVu Sans Mono, Menlo, monospace";

/// Which theme an SVG holds: both, under `prefers-color-scheme`, or one (`--theme`, cli.md 7.2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Theme {
    Both,
    Light,
    Dark,
}

impl Theme {
    /// The one theme a name gives, `light` or `dark`; any other name gives none, and each caller says what that means.
    pub fn from_name(name: &str) -> Option<Theme> {
        match name {
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            _ => None,
        }
    }
}

/// How an SVG writes its colours: as the CSS variables that its `<style>` defines, or, for a tool that reads none, as
/// the values of one theme.
enum Colours {
    Variables,
    Values { tokens: HashMap<&'static str, String>, dark: bool },
}

impl Colours {
    fn values(style: &style::Style, dark: bool) -> Colours {
        let tokens = TOKENS.iter().zip(&style.colors).map(|(token, (light, night))| (token.name, style::written(if dark { *night } else { *light })));
        Colours::Values { tokens: tokens.collect(), dark }
    }

    fn of(&self, colour: Colour) -> String {
        match (self, colour) {
            (Colours::Values { tokens, .. }, Colour::Token(token)) => tokens.get(token).cloned().unwrap_or_else(|| "none".to_owned()),
            (Colours::Values { dark, .. }, Colour::Written(light, night)) => style::written(if *dark { night } else { light }),
            (Colours::Variables, colour) => format!("var({})", colour_variable(colour)),
        }
    }

    fn token(&self, token: &'static str) -> String {
        self.of(Colour::Token(token))
    }
}

/// What the shapes are written with: the ids of the icons, and the colours.
struct Pen {
    icons: Vec<String>,
    colours: Colours,
}

/// `value / 10^scale` in its shortest decimal form, without an exponent.
pub fn decimal(value: i128, scale: u32) -> String {
    // The digits, then the text made once: an SVG writes hundreds of thousands of numbers (#260).
    let digits = value.unsigned_abs().to_string();
    let scale = scale as usize;
    let (whole, fraction) = match digits.len().checked_sub(scale).filter(|&whole| whole > 0) {
        Some(whole) => digits.split_at_checked(whole).unwrap_or((&digits, "")),
        None => ("0", digits.as_str()),
    };
    let fraction = fraction.trim_end_matches('0');
    // A fraction shorter than the scale starts with zeros.
    let zeros = if fraction.is_empty() { 0 } else { scale.saturating_sub(digits.len()) };
    let mut text = String::with_capacity(whole.len() + zeros + fraction.len() + 2);
    if value < 0 && (whole != "0" || !fraction.is_empty()) {
        text.push('-');
    }
    text.push_str(whole);
    if !fraction.is_empty() {
        text.push('.');
        text.extend(std::iter::repeat_n('0', zeros));
        text.push_str(fraction);
    }
    text
}

/// A length in hundredths of a unit.
fn n(value: i64) -> String {
    decimal(i128::from(value), 2)
}

/// Text for XML: `<`, `>`, `&` and quotes escaped; what XML 1.0 cannot hold, even escaped, as its code `⟨U+0000⟩`.
pub fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' => out.push_str("&#9;"),
            '\n' => out.push_str("&#10;"),
            '\r' => out.push_str("&#13;"),
            c if u32::from(c) < 0x20 || c == '\u{FFFE}' || c == '\u{FFFF}' => {
                out.push_str(&labcraft_types::text::code(c));
            }
            c => out.push(c),
        }
    }
}

fn attribute(name: &str, value: &str, out: &mut String) {
    out.push(' ');
    out.push_str(name);
    out.push_str("=\"");
    escape(value, out);
    out.push('"');
}

/// The CSS variable of a colour: that of its token, or one named after the two values of a colour that a file writes
/// (spec 11.2), which the `<style>` of the SVG defines in each theme.
fn colour_variable(colour: Colour) -> String {
    match colour {
        Colour::Token(token) => variable(token),
        Colour::Written(light, dark) => format!("--rgb-{light:06X}-{dark:06X}"),
    }
}

/// What an SVG writes of a drawing and of its overlay: everything, but for a structure in tabs its tabs and what the one arm
/// shown holds (notation 5.2).
struct Seen<'a> {
    drawing: &'a Drawing,
    overlay: Option<&'a Overlay>,
    /// Which of [`Drawing::arms`] show.
    arms: Vec<bool>,
}

impl<'a> Seen<'a> {
    /// `chosen`: the rank of the arm that a structure in tabs shows, by its key.
    fn new(drawing: &'a Drawing, overlay: Option<&'a Overlay>, chosen: impl Fn(&str) -> usize) -> Seen<'a> {
        Seen { drawing, overlay, arms: drawing.arms_shown(chosen) }
    }

    fn shows(&self, within: Option<usize>) -> bool {
        within.is_none_or(|arm| self.arms.get(arm).copied().unwrap_or(false))
    }

    fn groups(&self) -> impl Iterator<Item = &'a Group> {
        self.drawing.groups.iter().filter(|group| self.shows(group.within))
    }

    fn tabs(&self) -> impl Iterator<Item = &'a [Shape]> {
        let tabs = self.drawing.tabs.iter().filter(|tab| self.drawing.tab_shown(&self.arms, tab));
        tabs.map(|tab| if self.shows(Some(tab.arm)) { tab.shown.as_slice() } else { tab.other.as_slice() })
    }

    fn marks(&self) -> impl Iterator<Item = &'a Mark> {
        self.drawing.marks.iter().filter(|mark| self.shows(mark.within))
    }

    fn under(&self) -> impl Iterator<Item = &'a Layer> {
        self.overlay.into_iter().flat_map(|overlay| &overlay.under).filter(|layer| self.shows(layer.within))
    }

    fn bubbles(&self) -> impl Iterator<Item = &'a Bubble> {
        self.overlay.into_iter().flat_map(|overlay| &overlay.bubbles).filter(|bubble| self.shows(bubble.layer.within))
    }

    /// Every shape written.
    fn shapes(&self) -> impl Iterator<Item = &'a Shape> {
        let drawn = self.drawing.loose.iter().chain(self.groups().flat_map(|group| &group.shapes)).chain(self.tabs().flatten());
        let over = self.under().flat_map(|layer| &layer.shapes).chain(self.overlay.into_iter().flat_map(|overlay| &overlay.banner));
        drawn.chain(self.marks().flat_map(|mark| &mark.shapes)).chain(over).chain(self.bubbles().flat_map(|bubble| &bubble.layer.shapes))
    }

    /// Which of the `count` definitions of a drawing are written, its icons or its outlines, `used` giving the one that a shape
    /// uses: all of them but, in tabs, those that no shape written uses.
    fn defined(&self, count: usize, used: impl Fn(&Shape) -> Option<usize>) -> Vec<bool> {
        let mut defined = vec![self.arms.is_empty(); count];
        for index in self.shapes().filter_map(used) {
            if let Some(slot) = defined.get_mut(index) {
                *slot = true;
            }
        }
        defined
    }
}

/// The colours that files write, which the shapes of a drawing and of its overlay paint, each once, in order.
fn written_colours(seen: &Seen<'_>) -> BTreeSet<(style::Rgb, style::Rgb)> {
    let mut found = BTreeSet::new();
    for shape in seen.shapes() {
        if let Shape::Rect { paint, .. } | Shape::Circle { paint, .. } | Shape::Poly { paint, .. } | Shape::Outline { paint, .. } = shape {
            for colour in [paint.fill, paint.stroke].into_iter().flatten() {
                if let Colour::Written(light, dark) = colour {
                    found.insert((light, dark));
                }
            }
        }
    }
    found
}

fn style(paint: &Paint, colours: &Colours) -> String {
    let fill = paint.fill.map_or_else(|| "none".to_owned(), |colour| colours.of(colour));
    let mut style = match paint.stroke {
        Some(stroke) => format!("fill: {fill}; stroke: {}; stroke-width: {}", colours.of(stroke), n(paint.width)),
        None => format!("fill: {fill}"),
    };
    if paint.dashed && paint.stroke.is_some() {
        style.push_str("; stroke-dasharray: 3 2");
    }
    if paint.opacity < 100 {
        let _ = write!(style, "; opacity: {}", decimal(i128::from(paint.opacity), 2));
    }
    style
}

/// The values of the tokens of a drawing (`crate::style`), light or dark, then those of the colours that its files write.
fn values(style: &style::Style, written: &BTreeSet<(style::Rgb, style::Rgb)>, dark: bool, by_type: bool) -> String {
    TOKENS
        .iter()
        .zip(&style.colors)
        .filter(|(token, _)| (by_type || !crate::theme::is_type(token.name)) && !crate::theme::is_panel(token.name))
        .map(|(token, (light, night))| format!("{}: {};", variable(token.name), style::written(if dark { *night } else { *light })))
        .chain(written.iter().map(|&(light, night)| {
            format!("{}: {};", colour_variable(Colour::Written(light, night)), style::written(if dark { night } else { light }))
        }))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The SVG of a drawing.
pub fn svg(drawing: &Drawing, theme: Theme) -> String {
    svg_with(drawing, None, theme)
}

/// The SVG of a drawing with the values of a run over it (`docs/cli.md`, 7.3): the banner above the drawing, which makes
/// the image taller, then the veils, the hatching and the counters, then the bubbles, each in a `<g data-value>`. A structure
/// in tabs shows the arm that the run took, else the first (`--arms tabs`, 7.2).
pub fn svg_with(drawing: &Drawing, overlay: Option<&Overlay>, theme: Theme) -> String {
    let taken = |key: &str| overlay.and_then(|overlay| overlay.taken.get(key)).copied().unwrap_or(0);
    write_svg(&Seen::new(drawing, overlay, taken), theme, Colours::Variables)
}

/// The same SVG for a tool that is not a browser (`docs/ide.md`, 2): its colours are the values of one theme, with no CSS
/// variable and no media query. `arms`: the rank of the arm that each structure in tabs shows, by its key, the first by
/// default.
pub fn svg_of_values(drawing: &Drawing, overlay: Option<&Overlay>, arms: &HashMap<String, usize>, dark: bool) -> String {
    let theme = if dark { Theme::Dark } else { Theme::Light };
    let seen = Seen::new(drawing, overlay, |key| arms.get(key).copied().unwrap_or(0));
    write_svg(&seen, theme, Colours::values(&drawing.style, dark))
}

fn write_svg(seen: &Seen<'_>, theme: Theme, colours: Colours) -> String {
    let Seen { drawing, overlay, .. } = *seen;
    let mut out = String::new();
    let top = overlay.map_or(0, |overlay| overlay.top);
    let width = n(drawing.width.max(overlay.map_or(0, |overlay| overlay.width)));
    let height = n(drawing.height + top);
    out.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\"");
    attribute("viewBox", &format!("0 {} {width} {height}", n(-top)), &mut out);
    attribute("width", &width, &mut out);
    attribute("height", &height, &mut out);
    attribute("font-family", FONT_FAMILY, &mut out);
    if matches!(colours, Colours::Values { .. }) {
        // As `white-space: pre` below, for a tool that does not read it.
        attribute("xml:space", "preserve", &mut out);
    }
    attribute("data-schema", SCHEMA, &mut out);
    attribute("data-function", &drawing.function, &mut out);
    if drawing.undrawn {
        attribute("data-drawn", "false", &mut out);
    }
    out.push_str(">\n<style>\n");
    if matches!(colours, Colours::Variables) {
        let of = |dark| values(&drawing.style, &written_colours(seen), dark, drawing.by_type);
        let _ = writeln!(out, "svg {{ {} }}", of(theme == Theme::Dark));
        if theme == Theme::Both {
            let _ = writeln!(out, "@media (prefers-color-scheme: dark) {{ svg {{ {} }} }}", of(true));
        }
    }
    out.push_str("text { direction: ltr; unicode-bidi: isolate; white-space: pre; }\n</style>\n");
    let ground = colours.token("canvas.fill");
    if top > 0 {
        let _ = writeln!(out, "<rect y=\"{}\" width=\"{width}\" height=\"{height}\" style=\"fill: {ground}\"/>", n(-top));
    } else {
        let _ = writeln!(out, "<rect width=\"{width}\" height=\"{height}\" style=\"fill: {ground}\"/>");
    }
    let icons = icons(seen, &colours, &mut out);
    let pen = Pen { icons, colours };
    outlines(seen, &mut out);
    tiles(seen, &pen.colours, &mut out);
    for shape in &drawing.loose {
        write_shape(shape, &pen, &mut out);
    }
    for group in seen.groups() {
        out.push_str("<g");
        match (&group.arm, &group.wire) {
            // A branch of a `match` or a `handle`, written as its tab (cli.md 7.2).
            (Some(arm), _) => {
                attribute("data-arm", arm, &mut out);
                out.push_str(">\n");
            }
            // A wire, with the terminals it joins that have a form in the reports.
            (None, Some(wire)) => {
                attribute("data-wire", &wire.value, &mut out);
                if let Some(from) = &wire.from {
                    attribute("data-from", from, &mut out);
                }
                if !wire.to.is_empty() {
                    attribute("data-to", &wire.to.join(" "), &mut out);
                }
                if !wire.conversions.is_empty() {
                    attribute("data-conversion", &wire.conversions.join(", "), &mut out);
                }
                out.push_str(">\n");
            }
            // The terminals of a frame and their names, over its wires: in the `data-arm` of their arm, if any.
            (None, None) if group.terminals.is_some() => {
                if let Some(arm) = group.terminals.as_ref().and_then(|of| of.arm.as_ref()) {
                    attribute("data-arm", arm, &mut out);
                }
                out.push_str(">\n");
            }
            (None, None) => {
                attribute("data-node", &group.node, &mut out);
                out.push_str("><title>");
                escape(&group.title, &mut out);
                out.push_str("</title>\n");
            }
        }
        for shape in &group.shapes {
            write_shape(shape, &pen, &mut out);
        }
        out.push_str("</g>\n");
    }
    for tab in seen.tabs() {
        group(tab, &pen, &mut out);
    }
    for layer in seen.under() {
        group(&layer.shapes, &pen, &mut out);
    }
    for mark in seen.marks() {
        out.push_str("<g");
        attribute("data-code", &mark.code, &mut out);
        out.push_str(">\n");
        for shape in &mark.shapes {
            write_shape(shape, &pen, &mut out);
        }
        out.push_str("</g>\n");
    }
    for disc in drawing.discs(None).iter().filter(|disc| drawing.disc_shown(&seen.arms, disc)) {
        group(&crate::Disc::shapes((disc.x, disc.y)), &pen, &mut out);
    }
    if let Some(overlay) = overlay.filter(|overlay| !overlay.banner.is_empty()) {
        group(&overlay.banner, &pen, &mut out);
    }
    for bubble in seen.bubbles() {
        out.push_str("<g");
        attribute("data-value", &bubble.wire, &mut out);
        out.push_str("><title>");
        escape(&bubble.title, &mut out);
        out.push_str("</title>\n");
        for shape in &bubble.layer.shapes {
            write_shape(shape, &pen, &mut out);
        }
        out.push_str("</g>\n");
    }
    out.push_str("</svg>\n");
    out
}

/// Shapes in a `<g>` of their own, with no attribute.
fn group(shapes: &[Shape], pen: &Pen, out: &mut String) {
    out.push_str("<g>\n");
    for shape in shapes {
        write_shape(shape, pen, out);
    }
    out.push_str("</g>\n");
}

fn runs(runs: &[Run], colours: &Colours, out: &mut String) {
    match runs {
        [one] => {
            let _ = write!(out, " style=\"fill: {}\">", colours.token(one.token));
            escape(&one.text, out);
        }
        _ => {
            out.push('>');
            for run in runs {
                let _ = write!(out, "<tspan style=\"fill: {}\">", colours.token(run.token));
                escape(&run.text, out);
                out.push_str("</tspan>");
            }
        }
    }
}

/// The most marks that one straight stretch of a wire writes one by one. A longer one is a `<rect>` filled with a
/// `<pattern>` of one mark, so that the SVG does not grow with the length of its wires. Those of a drawing that a person
/// lays out stay below it.
const MARKS: i64 = 512;

/// The marks along a wire, its chevrons or its beads; none for another pattern.
fn rows(points: &[(i64, i64)], style: &WireStyle) -> Vec<Row> {
    match style.pattern {
        Pattern::Chevrons => crate::shape::rows(points, style::chevron_step()),
        Pattern::Beads => crate::shape::rows(points, style::bead_step()),
        Pattern::Solid | Pattern::Dotted | Pattern::DashDot | Pattern::Dashed => Vec::new(),
    }
}

/// Adds to the data of a path one mark of a wire that runs that way: a bead is a circle of `BEAD`, as two arcs.
fn mark(at: (i64, i64), way: (i64, i64), style: &WireStyle, data: &mut String) {
    if style.pattern == Pattern::Beads {
        let radius = crate::shape::BEAD / 2;
        let (r, d) = (n(radius), n(crate::shape::BEAD));
        let _ = write!(data, "M{} {} a{r} {r} 0 1 0 {d} 0 a{r} {r} 0 1 0 -{d} 0 ", n(at.0 - radius), n(at.1));
    } else {
        let [a, b, c] = crate::shape::chevron(at, way);
        let _ = write!(data, "M{} {} L{} {} L{} {} ", n(a.0), n(a.1), n(b.0), n(b.1), n(c.0), n(c.1));
    }
}

/// The path of the marks of a wire.
fn marks_path(data: &str, style: &WireStyle, colours: &Colours) -> String {
    let paint = if style.pattern == Pattern::Beads {
        format!("fill: {}; stroke: none", colours.token(style.token))
    } else {
        format!("fill: none; stroke: {}; stroke-width: {}", colours.token(style.ground), n(crate::shape::CHEVRON_STROKE))
    };
    format!("<path d=\"{}\" style=\"{paint}\"/>", data.trim_end())
}

/// The `<pattern>` of the marks of a wire that runs right, one mark in the middle of a tile as wide as the wire: its id, a
/// hash of what it draws as that of an icon, and the element after it.
fn tile(row: &Row, style: &WireStyle, colours: &Colours) -> (String, String) {
    let mut data = String::new();
    mark((row.step / 2, style.width / 2), (1, 0), style, &mut data);
    let (width, height) = (n(row.step), n(style.width));
    let body = format!(" patternUnits=\"userSpaceOnUse\" width=\"{width}\" height=\"{height}\">{}</pattern>", marks_path(&data, style, colours));
    (format!("marks-{:016x}", fnv(body.as_bytes())), body)
}

/// The patterns that the long stretches of the wires use, each once.
fn tiles(seen: &Seen<'_>, colours: &Colours, out: &mut String) {
    let mut found = std::collections::BTreeMap::new();
    for shape in seen.shapes() {
        if let Shape::Wire { points, style } = shape
            && let Some(row) = rows(points, style).iter().find(|row| row.count > MARKS)
        {
            found.extend([tile(row, style, colours)]);
        }
    }
    if found.is_empty() {
        return;
    }
    out.push_str("<defs>\n");
    for (id, body) in found {
        let _ = writeln!(out, "<pattern id=\"{id}\"{body}");
    }
    out.push_str("</defs>\n");
}

/// The marks of one long stretch: a rectangle from half a step before the first to half a step after the last, turned the
/// way that the wire runs, whose corner is that of the first tile.
fn long_row(row: &Row, style: &WireStyle, colours: &Colours, out: &mut String) {
    let Row { first: (x, y), way: (dx, dy), count, step } = *row;
    let (along, across) = (step / 2, style.width / 2);
    let corner = (x - dx * along + dy * across, y - dy * along - dx * across);
    let turn = match (dx, dy) {
        (0, 1) => " rotate(90)",
        (-1, _) => " rotate(180)",
        (0, -1) => " rotate(270)",
        _ => "",
    };
    let _ = writeln!(
        out,
        "<rect width=\"{}\" height=\"{}\" transform=\"translate({} {}){turn}\" style=\"fill: url(#{})\"/>",
        n(step * count),
        n(style.width),
        n(corner.0),
        n(corner.1),
        tile(row, style, colours).0
    );
}

/// Each icon once, as a `<symbol>` that the nodes `<use>`, so that an SVG holds an icon once however many calls show
/// it. Its id is a hash of what it draws, so that two SVGs inlined in one page share a symbol when they draw the same
/// icon; two different icons of one SVG whose hashes meet are told apart by a suffix.
/// The outlines of the blocks, each once, which their calls use (`Shape::Outline`): unpainted, so that each use paints it.
fn outlines(seen: &Seen<'_>, out: &mut String) {
    let outlines = &seen.drawing.outlines;
    let defined = seen.defined(outlines.len(), |shape| if let Shape::Outline { outline, .. } = shape { Some(*outline) } else { None });
    if !defined.contains(&true) {
        return;
    }
    out.push_str("<defs>\n");
    for ((index, points), _) in outlines.iter().enumerate().zip(defined).filter(|(_, defined)| *defined) {
        let points: Vec<String> = points.iter().map(|(x, y)| format!("{},{}", n(*x), n(*y))).collect();
        let _ = writeln!(out, "<polygon id=\"outline-{index}\" points=\"{}\"/>", points.join(" "));
    }
    out.push_str("</defs>\n");
}

fn icons(seen: &Seen<'_>, colours: &Colours, out: &mut String) -> Vec<String> {
    let icons = &seen.drawing.icons;
    let defined = seen.defined(icons.len(), |shape| if let Shape::Icon { icon, .. } = shape { Some(*icon) } else { None });
    if !defined.contains(&true) {
        return Vec::new();
    }
    out.push_str("<defs>\n");
    let mut ids = Vec::new();
    let mut written: HashMap<u64, Vec<String>> = HashMap::new();
    for (icon, defined) in icons.iter().zip(defined) {
        if !defined {
            ids.push(String::new());
            continue;
        }
        let mut body = String::new();
        attribute("viewBox", &format!("0 0 {} {}", icon.grid.0, icon.grid.1), &mut body);
        body.push_str(" overflow=\"hidden\">\n");
        for item in &icon.items {
            icon_item(item, colours, &mut body);
        }
        let hash = fnv(body.as_bytes());
        let bodies = written.entry(hash).or_default();
        // Two functions may draw the same icon: one symbol for both.
        let (index, new) = match bodies.iter().position(|other| *other == body) {
            Some(index) => (index, false),
            None => (bodies.len(), true),
        };
        let id = if index == 0 { format!("icon-{hash:016x}") } else { format!("icon-{hash:016x}-{index}") };
        if new {
            let _ = writeln!(out, "<symbol id=\"{id}\"{body}</symbol>");
            bodies.push(body);
        }
        ids.push(id);
    }
    out.push_str("</defs>\n");
    ids
}

/// FNV-1a on 64 bits: the same on every platform and in WASM.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3))
}

fn write_shape(shape: &Shape, pen: &Pen, out: &mut String) {
    let colours = &pen.colours;
    match shape {
        Shape::Rect { x, y, width, height, radius, paint } => {
            let _ = write!(out, "<rect x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"", n(*x), n(*y), n(*width), n(*height));
            if *radius > 0 {
                let _ = write!(out, " rx=\"{}\"", n(*radius));
            }
            let _ = writeln!(out, " style=\"{}\"/>", style(paint, colours));
        }
        Shape::Circle { x, y, radius, paint } => {
            let _ = writeln!(out, "<circle cx=\"{}\" cy=\"{}\" r=\"{}\" style=\"{}\"/>", n(*x), n(*y), n(*radius), style(paint, colours));
        }
        Shape::Poly { points, closed, paint } => {
            let points: Vec<String> = points.iter().map(|(x, y)| format!("{},{}", n(*x), n(*y))).collect();
            let element = if *closed { "polygon" } else { "polyline" };
            let _ = writeln!(out, "<{element} points=\"{}\" style=\"{}\"/>", points.join(" "), style(paint, colours));
        }
        Shape::Text { x, y, size, runs: text, ground, .. } => {
            if text.is_empty() {
                return;
            }
            if let Some(ground) = ground {
                let (x, y, width, height) = (n(ground.x), n(ground.y), n(ground.width), n(ground.height));
                let _ = writeln!(
                    out,
                    "<rect x=\"{x}\" y=\"{y}\" width=\"{width}\" height=\"{height}\" style=\"{}\"/>",
                    style(&Paint::fill(ground.token), colours)
                );
            }
            let _ = write!(out, "<text x=\"{}\" y=\"{}\" font-size=\"{}\"", n(*x), n(*y), decimal(i128::from(*size), 2));
            runs(text, colours, out);
            out.push_str("</text>\n");
        }
        Shape::Outline { x, y, outline, paint, .. } => {
            let _ = writeln!(out, "<use href=\"#outline-{outline}\" x=\"{}\" y=\"{}\" style=\"{}\"/>", n(*x), n(*y), style(paint, colours));
        }
        Shape::Icon { x, y, width, height, icon } => {
            let Some(id) = pen.icons.get(*icon) else { return };
            let _ = writeln!(out, "<use href=\"#{id}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>", n(*x), n(*y), n(*width), n(*height));
        }
        Shape::Wire { points, style } => wire(points, style, colours, out),
    }
}

/// The data of an orthogonal polyline, its corners rounded.
fn rounded(points: &[(i64, i64)]) -> String {
    let mut data = String::new();
    for corner in corners(points) {
        match corner {
            Corner::Point((x, y)) if data.is_empty() => {
                let _ = write!(data, "M{} {}", n(x), n(y));
            }
            Corner::Point((x, y)) => {
                let _ = write!(data, " L{} {}", n(x), n(y));
            }
            Corner::Round { from, corner, to } => {
                let _ = write!(data, " L{} {} Q{} {} {} {}", n(from.0), n(from.1), n(corner.0), n(corner.1), n(to.0), n(to.1));
            }
        }
    }
    data
}

/// A dash array of the SVG from dashes in hundredths of a unit.
fn dash_array(dashes: &[i64]) -> String {
    dashes.iter().map(|&dash| decimal(i128::from(dash), 2)).collect::<Vec<_>>().join(" ")
}

/// A wire, as its family draws it (notation 4.1): a stroke, the core of a sheath or a pipe, the ticks of an array, the
/// chevrons of an error, the beads of a queue.
fn wire(points: &[(i64, i64)], style: &WireStyle, colours: &Colours, out: &mut String) {
    let data = rounded(points);
    let token = colours.token(style.token);
    let dash = match style.pattern.dashes() {
        [] => String::new(),
        dashes => format!("; stroke-dasharray: {}", dash_array(dashes)),
    };
    let _ = writeln!(out, "<path d=\"{data}\" style=\"fill: none; stroke: {token}; stroke-width: {}{dash}\"/>", n(style.width));
    if let Some(core) = style.core {
        let _ = writeln!(out, "<path d=\"{data}\" style=\"fill: none; stroke: {}; stroke-width: {}\"/>", colours.token(core), n(style.core_width()));
    }
    if style.ticks > 0 {
        // A tick is a dash across the whole width of the wire, 1 along, one per dimension, every 8: a rung of the wire's
        // color in a sheath, a cut showing the ground in a solid wire.
        let dashes = dash_array(style.tick_dashes());
        let tick = if style.core.is_some() { token } else { colours.token(style.ground) };
        let _ =
            writeln!(out, "<path d=\"{data}\" style=\"fill: none; stroke: {tick}; stroke-width: {}; stroke-dasharray: {dashes}\"/>", n(style.width));
    }
    let (long, short): (Vec<Row>, Vec<Row>) = rows(points, style).into_iter().partition(|row| row.count > MARKS);
    let mut data = String::new();
    for (at, way) in short.iter().flat_map(Row::marks) {
        mark(at, way, style, &mut data);
    }
    if !data.is_empty() {
        let _ = writeln!(out, "{}", marks_path(&data, style, colours));
    }
    for row in &long {
        long_row(row, style, colours, out);
    }
}

fn icon_item(item: &IconItem, colours: &Colours, out: &mut String) {
    let token = colours.token(item.token);
    // Round ends and joins, its own `width` or 1.5 units of its grid (spec 11.1).
    let fill = if item.fill { token.as_str() } else { "none" };
    let paint = format!("fill: {fill}; stroke: {token}; stroke-width: {}; stroke-linecap: round; stroke-linejoin: round", n(item.width));
    match &item.shape {
        IconShape::Rect { x, y, width, height, radius } => {
            out.push_str("<rect");
            attribute("x", x, out);
            attribute("y", y, out);
            attribute("width", width, out);
            attribute("height", height, out);
            if let Some(radius) = radius {
                attribute("rx", radius, out);
            }
            attribute("style", &paint, out);
            out.push_str("/>\n");
        }
        IconShape::Circle { x, y, radius } => {
            out.push_str("<circle");
            attribute("cx", x, out);
            attribute("cy", y, out);
            attribute("r", radius, out);
            attribute("style", &paint, out);
            out.push_str("/>\n");
        }
        IconShape::Line { x1, y1, x2, y2 } => {
            out.push_str("<line");
            attribute("x1", x1, out);
            attribute("y1", y1, out);
            attribute("x2", x2, out);
            attribute("y2", y2, out);
            attribute("style", &paint, out);
            out.push_str("/>\n");
        }
        IconShape::Path { data } => {
            out.push_str("<path");
            attribute("d", data, out);
            attribute("style", &paint, out);
            out.push_str("/>\n");
        }
        IconShape::Text { x, y, size, runs: text } => {
            out.push_str("<text");
            attribute("x", x, out);
            attribute("y", y, out);
            attribute("font-size", size, out);
            out.push_str(" text-anchor=\"middle\"");
            runs(text, colours, out);
            out.push_str("</text>\n");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_is_written_in_its_shortest_form() {
        assert_eq!(n(0), "0");
        assert_eq!(n(722), "7.22");
        assert_eq!(n(1200), "12");
        assert_eq!(n(1250), "12.5");
        assert_eq!(n(-5), "-0.05");
        assert_eq!(n(-500), "-5");
        assert_eq!(n(i64::MAX), "92233720368547758.07");
        assert_eq!(decimal(15, 1), "1.5");
        assert_eq!(decimal(7, 0), "7");
        // Fewer digits than the scale: zeros after the point, those at the end left out.
        assert_eq!(decimal(5, 3), "0.005");
        assert_eq!(decimal(-50, 3), "-0.05");
        assert_eq!(decimal(0, 2), "0");
        assert_eq!(decimal(-100, 2), "-1");
    }

    #[test]
    fn xml_holds_every_text() {
        let mut out = String::new();
        escape("a<b>&\"'\u{0}\u{FFFF}\t", &mut out);
        assert_eq!(out, "a&lt;b&gt;&amp;&quot;&apos;\u{27E8}U+0000\u{27E9}\u{27E8}U+FFFF\u{27E9}&#9;");
    }

    /// An error wire of 4,800 from the origin, each way, worked by hand: its first chevron at 12, the last at 4,788, so 598 of
    /// them every 8. The rectangle is 4 across and 4,784 long, and starts 4 before the first; turned about its corner, the
    /// middle of its first tile, (4, 2), comes to the first chevron.
    #[test]
    fn a_long_row_of_marks_is_a_rectangle_along_its_wire() {
        let style = WireStyle { token: "wire.error", width: 400, pattern: Pattern::Chevrons, core: None, ticks: 0, ground: "canvas.fill" };
        let transforms = [
            ((1, 0), "translate(8 -2)"),
            ((0, 1), "translate(2 8) rotate(90)"),
            ((-1, 0), "translate(-8 2) rotate(180)"),
            ((0, -1), "translate(-2 -8) rotate(270)"),
        ];
        for ((dx, dy), transform) in transforms {
            let mut out = String::new();
            wire(&[(0, 0), (dx * 480_000, dy * 480_000)], &style, &Colours::Variables, &mut out);
            let rows: Vec<&str> = out.lines().skip(1).collect();
            let [row] = rows.as_slice() else { panic!("{out}") };
            assert!(row.starts_with(&format!("<rect width=\"4784\" height=\"4\" transform=\"{transform}\" style=\"fill: url(#marks-")), "{row}");
        }
    }
}
