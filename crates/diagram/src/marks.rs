//! What a diagnostic shows in an SVG (`docs/cli.md`, 7.1 and 7.2): the marks of its errors on a function that is drawn,
//! and, for one that is not, its frame with its diagnostics in place of the drawing.

use std::collections::{BTreeMap, HashMap};

use labcraft_types::{Code, Diagnostic, MAX_TEXT, Severity, text};

use crate::shape::{Drawing, Group, Mark, Paint, Placed, Run, Shape, TabKind, Token, WireStyle, token_of};
use crate::size::Text;
use crate::style;

/// The diagnostics that a function that is not drawn lists, at most *(proposed)*.
pub const MAX_LINES: usize = 32;

/// A function that is not drawn: its frame with its name, and its diagnostics, one per line, as the first line of a
/// report writes them (`docs/cli.md`, 4.1), each cut at 200 code points, at most [`MAX_LINES`], then how many are left
/// out of `total`. The place is in `ink.muted`, the severity and the code in `mark.invalid` for an error and in
/// `node.title` for a warning, the message in `node.title`. Each line carries its code.
pub fn undrawn(function: &str, diagnostics: &[Diagnostic], total: u64) -> Drawing {
    let title = Text::new(function, crate::size::any_text(), crate::size::large());
    let (x, y) = (style::margin(), style::margin());
    let mut lines: Vec<(String, Shape)> = Vec::new();
    for (index, diagnostic) in diagnostics.iter().take(MAX_LINES).enumerate() {
        let middle = y + style::frame_header() + style::grid() + style::mark_line() * index as i64;
        lines.push((diagnostic.code().as_str().to_owned(), line(diagnostic, x + style::label_start(), middle)));
    }
    let left_out = total.saturating_sub(lines.len() as u64);
    let mut loose = Vec::new();
    let mut widest = title.width;
    for (_, shape) in &lines {
        if let Shape::Text { width, .. } = shape {
            widest = widest.max(*width);
        }
    }
    let more = (left_out > 0).then(|| {
        let text = Text::new(&format!("{left_out} more"), u64::MAX, crate::size::medium());
        widest = widest.max(text.width);
        text.at(x + style::label_start(), y + style::frame_header() + style::grid() + style::mark_line() * lines.len() as i64, "ink.muted")
    });
    let rows = lines.len() as i64 + i64::from(more.is_some());
    let width = widest + 2 * style::label_start();
    let height = style::frame_header() + style::mark_line() * rows.max(1) + style::grid();
    loose.push(Shape::Rect { x, y, width, height, radius: style::radius(), paint: Paint::both("frame.fill.1", "frame.stroke", style::outline()) });
    loose.push(title.at(x + style::label_start(), y + style::frame_header() / 2, "node.title"));
    loose.extend(more);
    Drawing {
        function: function.to_owned(),
        width: x + width + style::margin(),
        height: y + height + style::margin(),
        loose,
        marks: lines.into_iter().map(|(code, shape)| Mark { code, shapes: vec![shape], within: None, nodes: Vec::new() }).collect(),
        undrawn: true,
        style: style::current(),
        ..Drawing::default()
    }
}

/// One line of a diagnostic, in three parts: its place, its severity and code, its message.
fn line(diagnostic: &Diagnostic, x: i64, middle: i64) -> Shape {
    let place = match diagnostic.span {
        Some(span) => format!("{}:{}:{}: ", diagnostic.file, span.start.line, span.start.column),
        None => format!("{}: ", diagnostic.file),
    };
    let (severity, token) = match diagnostic.severity() {
        Severity::Error => ("error", "mark.invalid"),
        Severity::Warning => ("warning", "node.title"),
    };
    let parts =
        [(place, "ink.muted"), (format!("{severity}[{}]", diagnostic.code().as_str()), token), (format!(": {}", diagnostic.message), "node.title")];
    // Cut at 200 code points as a report cuts (`docs/cli.md`, 4.2): 199 of them, and `…`.
    let total: usize = parts.iter().map(|(part, _)| part.chars().count()).sum();
    let mut budget = if total > MAX_TEXT { MAX_TEXT - 1 } else { usize::MAX };
    let mut runs = Vec::new();
    let mut cells = 0u64;
    for (part, token) in parts {
        if budget == 0 {
            break;
        }
        let kept: String = part.chars().take(budget).collect();
        budget = budget.saturating_sub(kept.chars().count());
        let cut = budget == 0 && total > MAX_TEXT;
        let kept = if cut { format!("{kept}\u{2026}") } else { kept };
        let shown = text::show(&kept, u64::MAX);
        cells = cells.saturating_add(shown.cells);
        runs.extend(shown.runs.into_iter().map(|(ink, text)| Run { token: token_of(ink, token), text }));
    }
    let width = text::width(cells, crate::size::medium()).unwrap_or(i64::MAX / 4);
    let y = middle + crate::size::half_cap(crate::size::medium());
    Shape::Text { x, y, size: crate::size::medium(), width, runs, detail: crate::Detail::Title, ground: None }
}

/// The marks of the errors of `diagnostics` on a drawing (`docs/cli.md`, 7.1): each wire at fault drawn again in
/// `mark.invalid` (notation 4.2), each node at fault outlined in it, and the frame of the function for an error that
/// names neither. A wire left open (`LC5025`) is marked alone, not the other wires of its value. The names that a wire runs under are
/// drawn again over its mark (notation 5). Each mark carries its code, and in tabs the arm that holds what it marks. A warning
/// has no mark: the report lists it.
pub fn mark(drawing: &mut Drawing, diagnostics: &[Diagnostic]) {
    let mut marks = Vec::new();
    for diagnostic in diagnostics.iter().filter(|diagnostic| diagnostic.severity() == Severity::Error) {
        let mut found = Found::default();
        let mut over: Vec<(Option<usize>, &[Shape])> = Vec::new();
        for wire in &diagnostic.wires {
            match &wire.value {
                // The path of the reader it names, from the source; else the first one, from its source.
                Some(value) => {
                    for group in &drawing.groups {
                        let Some(of) = &group.wire else { continue };
                        // A wire left open is marked by its entry: it has no reader to name it, and the other wires of its value are sound.
                        if diagnostic.code() == Code::Lc5025 {
                            if of.left_open.is_some() && of.left_open == diagnostic.span.map(|span| span.start.line) {
                                found.add(group.within, group.shapes.iter().cloned());
                                over_wire(drawing, group, group.open_line(), &mut over);
                            }
                            continue;
                        }
                        if wire.to.is_none() && wire.from.is_some() && wire.from != of.from {
                            continue;
                        }
                        // A group bears one name, and a reader may read its value by another (`m = x`), which its entry says, at the
                        // same rank as the reader: `m -> z.a`.
                        let read_as = |rank: usize| of.entries.get(rank)?.as_deref()?.split_once(" -> ").map(|(name, _)| name);
                        let path = of.readers.iter().enumerate().find(|(rank, (form, _))| {
                            (wire.to.is_none() || *form == wire.to) && (of.value == *value || read_as(*rank) == Some(value.as_str()))
                        });
                        if let Some((_, (_, points))) = path {
                            found.add(group.within, [Shape::Wire { points: points.clone(), style: invalid(group) }]);
                            over_wire(drawing, group, points, &mut over);
                        }
                    }
                }
                // A terminal alone: the node that has it.
                None => {
                    let terminal = wire.to.as_ref().or(wire.from.as_ref());
                    let node = terminal.and_then(|terminal| terminal.rsplit_once('.')).map(|(node, _)| node);
                    if let Some(node) = node.and_then(|node| outline(drawing, node)) {
                        found.outline(node);
                    }
                }
            }
        }
        if found.0.is_empty() {
            let line = diagnostic.span.map(|span| span.start.line);
            let node = match diagnostic.node.as_ref().and_then(|node| node.name.as_deref()) {
                Some(name) => named(drawing, name, line.unwrap_or(0)),
                None => line.and_then(|line| outline(drawing, &format!("@{line}"))),
            };
            if let Some(node) = node {
                found.outline(node);
            }
        }
        // Nothing of the drawing: the frame of the function, which only its mark draws (notation 5).
        if found.0.is_empty() {
            let frame = drawing.bodies.first().map(|body| {
                let (x, y, width, height) = body.frame;
                Shape::Rect { x, y, width, height, radius: style::radius(), paint: Paint::stroke("mark.invalid", style::mark_width()) }
            });
            found.add(None, frame);
        }
        for (within, shapes) in over {
            found.add(within, shapes.iter().cloned());
        }
        let code = diagnostic.code().as_str();
        marks.extend(found.0.into_iter().map(|(within, shapes, nodes)| Mark { code: code.to_owned(), shapes, within, nodes }));
    }
    drawing.marks.extend(marks);
}

/// What a diagnostic marks, by the arm in tabs that holds it, with the nodes it outlines: one list when every arm is unfolded.
#[derive(Default)]
struct Found(Vec<(Option<usize>, Vec<Shape>, Vec<usize>)>);

impl Found {
    fn add(&mut self, within: Option<usize>, shapes: impl IntoIterator<Item = Shape>) {
        match self.0.iter_mut().find(|(arm, ..)| *arm == within) {
            Some((_, held, _)) => held.extend(shapes),
            None => self.0.push((within, shapes.into_iter().collect(), Vec::new())),
        }
    }

    fn outline(&mut self, node: Node<'_>) {
        self.add(node.within, [around(node.placed)]);
        if let Some((.., nodes)) = self.0.iter_mut().find(|(arm, ..)| *arm == node.within) {
            nodes.push(node.index);
        }
    }
}

/// Adds to `over`, once each, the names and the constants at the terminals of the frame around the wire `group` that lie over it
/// along `points` (notation 5).
fn over_wire<'a>(drawing: &'a Drawing, group: &Group, points: &[(i64, i64)], over: &mut Vec<(Option<usize>, &'a [Shape])>) {
    for edges in drawing.groups.iter().filter(|edges| edges.within == group.within) {
        for &(from, to) in edges.terminals.iter().flat_map(|of| &of.over_wires) {
            let Some(shapes) = edges.shapes.get(from..to) else { continue };
            let (left, top, right, bottom) = match shapes.first() {
                Some(Shape::Text { ground: Some(ground), .. }) => (ground.x, ground.y, ground.x + ground.width, ground.y + ground.height),
                Some(first) => crate::extent(first),
                None => continue,
            };
            let under = points
                .iter()
                .zip(points.iter().skip(1))
                .any(|(a, b)| a.0.min(b.0) < right && a.0.max(b.0) > left && a.1.min(b.1) < bottom && a.1.max(b.1) > top);
            if under && !over.contains(&(group.within, shapes)) {
                over.push((group.within, shapes));
            }
        }
    }
}

/// The style of a wire of this group in `mark.invalid`, its pattern kept.
fn invalid(group: &Group) -> WireStyle {
    let style = group.shapes.iter().find_map(|shape| match shape {
        Shape::Wire { style, .. } => Some(*style),
        _ => None,
    });
    let (width, pattern) =
        style.map_or((style::mark_width(), crate::shape::Pattern::Solid), |style| (style.width.max(style::mark_width()), style.pattern));
    let ground = style.map_or("canvas.fill", |style| style.ground);
    WireStyle { token: "mark.invalid", width, pattern, core: None, ticks: 0, ground }
}

/// A node of the drawing: its index in [`Drawing::placed`], how a diagnostic names it, and the arm in tabs that holds it.
#[derive(Clone, Copy)]
struct Node<'a> {
    index: usize,
    placed: &'a Placed,
    name: &'a str,
    within: Option<usize>,
}

fn nodes(drawing: &Drawing) -> impl Iterator<Item = Node<'_>> {
    let nodes = drawing.groups.iter().filter(|group| group.is_node()).zip(&drawing.placed);
    nodes.enumerate().map(|(index, (group, placed))| Node { index, placed, name: &group.node, within: group.within })
}

/// The node `name` of a diagnostic on `line`, if the drawing has it. Two arms can each have a node of one name: it is the last of them to
/// start at that line or before it, since a diagnostic can be on a line inside its node; else the one that alone has the name.
fn named<'a>(drawing: &'a Drawing, name: &str, line: u32) -> Option<Node<'a>> {
    // A diagnostic writes a label without its `#`.
    let bears = |written: &str| written.trim_start_matches('#') == name;
    let above = nodes(drawing).filter(|node| bears(node.name) && (1..=line).contains(&node.placed.line));
    above.max_by_key(|node| node.placed.line).or_else(|| nodes(drawing).find(|node| bears(&node.placed.name)))
}

/// The node of that name, if the drawing has it.
fn outline<'a>(drawing: &'a Drawing, name: &str) -> Option<Node<'a>> {
    nodes(drawing).find(|node| node.name == name)
}

/// The outline of a node at fault, around its block.
fn around(placed: &Placed) -> Shape {
    Shape::Rect {
        x: placed.x - style::mark_around(),
        y: placed.y - style::mark_around(),
        width: placed.width + 2 * style::mark_around(),
        height: placed.height + 2 * style::mark_around(),
        // Around a structure, its corners are those of its frame (notation 5).
        radius: if placed.holds.is_empty() { style::radius() } else { style::frame_radius() } + style::mark_around(),
        paint: Paint::stroke("mark.invalid", style::mark_width()),
    }
}

/// Half the size across of the disc of an error (diagram-editing.md 2.5), and with the ring that parts it from what is under it.
pub const DISC: i64 = 700;
const DISC_RING: i64 = DISC + 100;

/// The ink of the `!` of a disc, on `mark.invalid`.
const ON_INVALID: Token = "badge.text";

/// The disc of an error, over the marks (diagram-editing.md 2.5): its centre, and what it is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Disc {
    pub x: i64,
    pub y: i64,
    pub on: DiscOn,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiscOn {
    /// A node with an error, by its index in [`Drawing::placed`], and the arm in tabs that holds it.
    Node { placed: usize, within: Option<usize> },
    /// A tab whose arm holds an error, or the title of a selector while an arm that it does not show does, by its index in
    /// [`Drawing::tabs`].
    Tab(usize),
}

impl Disc {
    /// Its shapes, around `centre`.
    pub fn shapes((x, y): (i64, i64)) -> Vec<Shape> {
        let circle = |y: i64, radius: i64, token: Token| Shape::Circle { x, y, radius, paint: Paint::fill(token) };
        vec![
            circle(y, DISC_RING, "canvas.fill"),
            circle(y, DISC, "mark.invalid"),
            Shape::Rect { x: x - 100, y: y - 400, width: 200, height: 500, radius: 100, paint: Paint::fill(ON_INVALID) },
            circle(y + 300, 110, ON_INVALID),
        ]
    }
}

impl Drawing {
    /// For each of [`Drawing::arms`], whether it holds an error, at any depth. Those of the node `waiting` do not count.
    pub fn arms_at_fault(&self, waiting: Option<usize>) -> Vec<bool> {
        let mut found = vec![false; self.arms.len()];
        for mark in self.marks.iter().filter(|mark| !waits(mark, waiting)) {
            let mut around = mark.within;
            while let Some(arm) = around
                && let Some(slot) = found.get_mut(arm).filter(|slot| !**slot)
            {
                *slot = true;
                around = self.arms.get(arm).and_then(|arm| arm.within);
            }
        }
        found
    }

    /// The disc of each node with an error, and of each tab that leads to one. `waiting`: a node just added on the canvas, which has
    /// none yet.
    pub fn discs(&self, waiting: Option<usize>) -> Vec<Disc> {
        let marks = self.marks.iter().filter(|mark| !waits(mark, waiting));
        let nodes: BTreeMap<usize, Option<usize>> = marks.flat_map(|mark| mark.nodes.iter().map(move |&node| (node, mark.within))).collect();
        let mut discs: Vec<Disc> = nodes
            .into_iter()
            .filter(|&(placed, _)| Some(placed) != waiting)
            .filter_map(|(placed, within)| {
                let (x, y) = self.disc_of_node(placed)?;
                Some(Disc { x, y, on: DiscOn::Node { placed, within } })
            })
            .collect();
        let at_fault = self.arms_at_fault(waiting);
        // How many arms of each structure hold one.
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for (arm, _) in self.arms.iter().zip(&at_fault).filter(|(_, at_fault)| **at_fault) {
            *counts.entry(arm.structure.as_str()).or_default() += 1;
        }
        for (index, tab) in self.tabs.iter().enumerate() {
            let its_own = at_fault.get(tab.arm).copied().unwrap_or(false);
            let count = self.arms.get(tab.arm).and_then(|arm| counts.get(arm.structure.as_str())).copied().unwrap_or(0);
            let has_one = match tab.kind {
                TabKind::Tab => its_own,
                TabKind::Name => count > usize::from(its_own),
                TabKind::Step => false,
            };
            if has_one {
                // On its corner, a little higher, off the end of its title.
                discs.push(Disc { x: tab.x + tab.width, y: tab.y - 100, on: DiscOn::Tab(index) });
            }
        }
        discs
    }

    /// Whether a disc shows, `arms` being those of [`Drawing::arms_shown`].
    pub fn disc_shown(&self, arms: &[bool], disc: &Disc) -> bool {
        match disc.on {
            DiscOn::Node { within, .. } => within.is_none_or(|arm| arms.get(arm).copied().unwrap_or(false)),
            DiscOn::Tab(tab) => self.tabs.get(tab).is_some_and(|tab| self.tab_shown(arms, tab)),
        }
    }

    /// The centre of the disc of a node: the top-right corner of its outline, or above it or on its right where it would cover a
    /// terminal, the label or the name of the node.
    fn disc_of_node(&self, placed: usize) -> Option<(i64, i64)> {
        let node = self.placed.get(placed)?;
        let (mut x, mut y) = (node.x + node.width + style::mark_around(), node.y - style::mark_around());
        let covers = |(x, y): (i64, i64), (left, top, width, height): crate::Area| {
            left < x + DISC_RING && left + width > x - DISC_RING && top < y + DISC_RING && top + height > y - DISC_RING
        };
        let half = style::terminal() / 2;
        for port in self.ports.iter().filter(|port| port.placed == Some(placed) && !port.latent) {
            let area = port.square.unwrap_or((port.x - half, port.y - half, 2 * half, 2 * half));
            if covers((x, y), area) {
                y = area.1 - DISC_RING;
            }
        }
        for area in [node.label_box, node.name_box].into_iter().flatten() {
            if covers((x, y), area) {
                x = area.0 + area.2 + DISC_RING;
            }
        }
        Some((x, y))
    }
}

/// Whether a mark is that of the node `waiting` alone.
fn waits(mark: &Mark, waiting: Option<usize>) -> bool {
    waiting.is_some_and(|waiting| !mark.nodes.is_empty() && mark.nodes.iter().all(|&node| node == waiting))
}

#[cfg(test)]
mod tests {
    use labcraft_types::{Code, Position, Span};

    use super::*;

    fn at(line: u32, column: u32) -> Span {
        Span { start: Position { line, column }, end: Position { line, column: column + 1 } }
    }

    fn texts(shape: &Shape) -> Vec<(&str, &str)> {
        match shape {
            Shape::Text { runs, .. } => runs.iter().map(|run| (run.token, run.text.as_str())).collect(),
            _ => Vec::new(),
        }
    }

    #[test]
    fn a_line_reads_as_the_first_line_of_a_report() {
        let diagnostic = Diagnostic::new(Code::Lc2001, "unknown value `x`", "broken.lcf").with_span(at(4, 9));
        let shape = line(&diagnostic, 0, 0);
        assert_eq!(texts(&shape), [("ink.muted", "broken.lcf:4:9: "), ("mark.invalid", "error[LC2001]"), ("node.title", ": unknown value `x`")]);
        let warning = Diagnostic::new(Code::Lc4101, "m", "a.lcf");
        assert_eq!(texts(&line(&warning, 0, 0)), [("ink.muted", "a.lcf: "), ("node.title", "warning[LC4101]"), ("node.title", ": m")]);
    }

    #[test]
    fn a_long_line_is_cut_at_200_code_points() {
        let diagnostic = Diagnostic::new(Code::Lc2001, "é".repeat(300), "a.lcf");
        let shape = line(&diagnostic, 0, 0);
        let whole: String = texts(&shape).iter().map(|(_, text)| *text).collect();
        assert_eq!(whole.chars().count(), 200);
        assert!(whole.ends_with('\u{2026}') && whole.starts_with("a.lcf: error[LC2001]: é"));
    }

    #[test]
    fn a_function_that_is_not_drawn_lists_32_diagnostics_and_how_many_are_left_out() {
        let diagnostics: Vec<Diagnostic> = (1..=40).map(|line| Diagnostic::new(Code::Lc1001, "m", "a.lcf").with_span(at(line, 1))).collect();
        let drawing = undrawn("a", &diagnostics, 41);
        assert!(drawing.undrawn);
        assert_eq!(drawing.marks.len(), MAX_LINES);
        assert!(drawing.marks.iter().all(|mark| mark.code == "LC1001"));
        let more: Vec<_> = drawing.loose.iter().flat_map(texts).collect();
        assert!(more.contains(&("ink.muted", "9 more")), "{more:?}");
        assert!(more.contains(&("node.title", "a")));
    }
}
