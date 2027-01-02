//! From the shapes of a drawing to what egui paints: a mesh for the shapes of each group, tessellated once per drawing
//! and per step of zoom and then only moved and scaled, the galleys of its texts, its icons.

use std::collections::HashMap;
use std::sync::Arc;

use egui::epaint::text::{LayoutJob, TextFormat, TextOptions, TextWrapping};
use egui::epaint::{
    CircleShape, CornerRadius, Mesh, PathShape, PathStroke, RectShape, Shape as Painted2, Stroke, StrokeKind, TessellationOptions, Tessellator,
    TextShape,
};
use egui::{Color32, FontId, Galley, Pos2, Rect, Vec2};
use labcraft_diagram::{
    Corner, Detail, Drawing, Group, IconDrawing, IconDrawn, IconShape, Overlay, Paint, PathSegment, Pattern, Run, Shape, WireStyle, chevrons, corners,
};

use crate::Theme;
use crate::fonts::family;
use crate::pixels::Scale;

/// What a cache is good for: one drawing, one theme, one step of zoom, one density of pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Key {
    pub generation: u64,
    pub theme: Theme,
    pub step: u32,
    pub pixels: u32,
    /// Whether the shapes are on whole pixels ([`crate::pixels`]).
    pub whole: bool,
    /// Whether the zoom is under `zoom.coarse`, where the groups leave their fine shapes out (notation 7).
    pub coarse: bool,
}

/// The state of the fonts that galleys depend on: a galley kept across a reset of the atlas would show other glyphs, or
/// none.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Stamp {
    size: [usize; 2],
    faces: usize,
    fill: f32,
    /// The options of the text: egui 0.37 gives the dark and the light theme each their own, and empties the atlas when
    /// they change, at the pass after the theme changed. The fill alone may not show it: the texts of the panels can
    /// fill it again as far as it was.
    options: TextOptions,
}

impl Stamp {
    fn of(ctx: &egui::Context) -> Stamp {
        ctx.fonts(|fonts| Stamp {
            size: fonts.font_image_size(),
            faces: fonts.definitions().font_data.len(),
            fill: fonts.font_atlas_fill_ratio(),
            options: *fonts.options(),
        })
    }

    /// Whether the galleys made under `self` still hold under `now`: the atlas only grows between two resets.
    fn holds(self, now: Stamp) -> bool {
        self.size == now.size && self.faces == now.faces && now.fill >= self.fill && self.options == now.options
    }
}

/// The caches of the canvas.
#[derive(Default)]
pub struct Painter {
    key: Option<Key>,
    stamp: Option<Stamp>,
    loose: Option<Arc<Painted>>,
    groups: HashMap<usize, Arc<Painted>>,
    tabs: HashMap<(usize, bool), Arc<Painted>>,
    marks: HashMap<usize, Arc<Painted>>,
    disc: Option<Arc<Painted>>,
    /// The lines of the enlarged arrays that scroll, by the index of the node in [`Drawing::placed`] and the line.
    rows: HashMap<(usize, usize), Arc<Painted>>,
    values: HashMap<Over, Arc<Painted>>,
    /// The boxes of the values at the inputs of a node, by its index in [`Drawing::placed`], each with the group of its
    /// wire, in units: what they cover of the bubbles.
    boxes: HashMap<usize, Arc<Vec<(usize, Rect)>>>,
}

/// A part of the values of a run over the drawing (notation 6.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Over {
    /// A layer under the bubbles: a veil, a hatching, an outline, a counter.
    Under(usize),
    Banner,
    Bubble(usize),
    /// The iteration selector of a loop.
    Selector(usize),
    /// The values at the inputs of a node, by its index in [`Drawing::placed`], hovered or selected.
    Inputs(usize),
    /// The outline of the node selected, or the halo of the wire selected, by its group.
    SelectedNode(usize),
    SelectedWire(usize),
}

impl Painter {
    /// At each frame: the caches go when what they were made for changed.
    pub fn begin(&mut self, ctx: &egui::Context, key: Key) {
        let stamp = Stamp::of(ctx);
        let holds = self.stamp.is_some_and(|before| before.holds(stamp));
        if self.key != Some(key) || !holds {
            self.loose = None;
            self.groups.clear();
            self.tabs.clear();
            self.marks.clear();
            self.disc = None;
            self.rows.clear();
            self.values.clear();
            self.boxes.clear();
            self.key = Some(key);
        }
        self.stamp = Some(stamp);
    }

    pub fn loose(&mut self, ctx: &egui::Context, drawing: &Drawing, theme: Theme, scale: &Scale) -> Option<Arc<Painted>> {
        if self.loose.is_none() {
            self.loose = Some(Arc::new(Painted::of(ctx, drawing, &drawing.loose, theme, scale)));
        }
        self.loose.clone()
    }

    pub fn group(&mut self, ctx: &egui::Context, drawing: &Drawing, index: usize, theme: Theme, scale: &Scale) -> Option<Arc<Painted>> {
        let group = drawing.groups.get(index)?;
        let coarse = self.key.is_some_and(|key| key.coarse);
        let painted = || Painted::of_group(ctx, drawing, (group, &group.shapes), coarse, theme, scale);
        Some(self.groups.entry(index).or_insert_with(|| Arc::new(painted())).clone())
    }

    pub fn tab(&mut self, ctx: &egui::Context, drawing: &Drawing, index: usize, shown: bool, theme: Theme, scale: &Scale) -> Option<Arc<Painted>> {
        let tab = drawing.tabs.get(index)?;
        let shapes = if shown { &tab.shown } else { &tab.other };
        Some(self.tabs.entry((index, shown)).or_insert_with(|| Arc::new(Painted::of(ctx, drawing, shapes, theme, scale))).clone())
    }

    /// Line `line` of the enlarged array `placed` that scrolls (notation 2.7, "Size"), made when first shown.
    pub fn row(&mut self, ctx: &egui::Context, drawing: &Drawing, placed: usize, line: usize, theme: Theme, scale: &Scale) -> Option<Arc<Painted>> {
        let shapes = drawing.placed.get(placed)?.array.as_ref()?.scroll.as_ref()?.rows.get(line)?;
        Some(self.rows.entry((placed, line)).or_insert_with(|| Arc::new(Painted::of(ctx, drawing, shapes, theme, scale))).clone())
    }

    pub fn mark(&mut self, ctx: &egui::Context, drawing: &Drawing, index: usize, theme: Theme, scale: &Scale) -> Option<Arc<Painted>> {
        let mark = drawing.marks.get(index)?;
        Some(self.marks.entry(index).or_insert_with(|| Arc::new(Painted::of(ctx, drawing, &mark.shapes, theme, &scale.in_arm(mark.within)))).clone())
    }

    /// The disc of an error, around the origin.
    pub fn disc(&mut self, ctx: &egui::Context, drawing: &Drawing, theme: Theme, scale: &Scale) -> Arc<Painted> {
        let shapes = || labcraft_diagram::Disc::shapes((0, 0));
        self.disc.get_or_insert_with(|| Arc::new(Painted::of(ctx, drawing, &shapes(), theme, scale))).clone()
    }

    /// The values of a run changed, an iteration moved: only what is painted of them goes, not the drawing.
    pub fn clear_values(&mut self) {
        self.values.clear();
        self.boxes.clear();
    }

    /// The selection changed: the halo of a wire is that of the branches selected.
    pub fn forget_wires(&mut self) {
        self.values.retain(|over, _| !matches!(over, Over::SelectedWire(_)));
    }

    /// The boxes of the values at the inputs of a node, made when first asked for.
    pub fn input_boxes(&mut self, placed: usize, make: impl FnOnce() -> Vec<(usize, Rect)>) -> Arc<Vec<(usize, Rect)>> {
        self.boxes.entry(placed).or_insert_with(|| Arc::new(make())).clone()
    }

    /// A part of the values of a run, its shapes those of `overlay`.
    pub fn over(
        &mut self,
        ctx: &egui::Context,
        drawing: &Drawing,
        overlay: &Overlay,
        over: Over,
        theme: Theme,
        scale: &Scale,
    ) -> Option<Arc<Painted>> {
        let shapes = match over {
            Over::Under(index) => &overlay.under.get(index)?.shapes,
            Over::Banner => &overlay.banner,
            Over::Bubble(index) => &overlay.bubbles.get(index)?.layer.shapes,
            Over::Selector(index) => &overlay.selectors.get(index)?.layer.shapes,
            Over::Inputs(_) | Over::SelectedNode(_) | Over::SelectedWire(_) => return None,
        };
        Some(self.values.entry(over).or_insert_with(|| Arc::new(Painted::of(ctx, drawing, shapes, theme, scale))).clone())
    }

    /// A part over the drawing whose shapes are made when it is first painted: the values at the inputs of a node, the
    /// selection.
    pub fn made(
        &mut self,
        ctx: &egui::Context,
        drawing: &Drawing,
        over: Over,
        theme: Theme,
        scale: &Scale,
        make: impl FnOnce() -> Vec<Shape>,
    ) -> Arc<Painted> {
        self.values.entry(over).or_insert_with(|| Arc::new(Painted::of(ctx, drawing, &make(), theme, scale))).clone()
    }
}

/// A text laid out at the step: the top-left of its galley, from the corner of the drawing, in points of the step.
struct Text {
    at: Pos2,
    galley: Arc<Galley>,
    detail: Detail,
    /// Painted just before the text, in points of the step from the corner of the drawing.
    ground: Option<(Rect, Color32)>,
}

/// An icon: the area of its grid, in units, and what it draws, tessellated at the step from the corner of that area.
struct Icon {
    area: Rect,
    mesh: Arc<Mesh>,
    texts: Vec<Text>,
}

/// The shapes of a group, ready to paint: a mesh in points of the step from the corner of the drawing, its texts, its
/// icons.
pub struct Painted {
    mesh: Arc<Mesh>,
    texts: Vec<Text>,
    icons: Vec<Icon>,
}

impl Painted {
    /// The shapes that `group` draws, or those that stand for them, in the same order: a small zoom, `coarse`, leaves out the fine ones.
    pub(crate) fn of_group(
        ctx: &egui::Context,
        drawing: &Drawing,
        (group, shapes): (&Group, &[Shape]),
        coarse: bool,
        theme: Theme,
        scale: &Scale,
    ) -> Painted {
        let scale = &scale.in_arm(group.within);
        let Some((from, to)) = group.terminals.as_ref().map(|of| of.fine).filter(|(from, to)| coarse && from < to) else {
            return Painted::of(ctx, drawing, shapes, theme, scale);
        };
        let kept: Vec<Shape> = shapes.iter().enumerate().filter(|(at, _)| !(from..to).contains(at)).map(|(_, shape)| shape.clone()).collect();
        Painted::of(ctx, drawing, &kept, theme, scale)
    }

    pub(crate) fn of(ctx: &egui::Context, drawing: &Drawing, shapes: &[Shape], theme: Theme, scale: &Scale) -> Painted {
        let (step, pixels) = (scale.step, scale.pixels());
        let shapes = scale.fitted(drawing, shapes);
        let size = ctx.fonts(|fonts| fonts.font_image_size());
        let discs = Vec::new();
        let mut options = ctx.tessellation_options(TessellationOptions::clone);
        if pixels.is_some() {
            // They are on pixels already, by a rule of their own.
            (options.round_rects_to_pixels, options.round_line_segments_to_pixels) = (false, false);
        }
        let mut tessellator = Tessellator::new(ctx.pixels_per_point(), options, size, discs);
        let mut mesh = Mesh::default();
        let mut texts = Vec::new();
        let mut icons = Vec::new();
        for shape in shapes.iter() {
            match shape {
                Shape::Text { x, y, size, width, runs, detail, ground } => {
                    if let Some(mut text) = text(ctx, (*x, *y), *size, *width, runs, *detail, theme, step) {
                        text.ground = ground.map(|ground| {
                            let area = Rect::from_min_size(
                                point(ground.x, ground.y, step),
                                Vec2::new(length(ground.width, step), length(ground.height, step)),
                            );
                            (area, theme.color(ground.token))
                        });
                        texts.push(text);
                    }
                }
                Shape::Icon { x, y, width, height, icon } => {
                    if let Some(found) = drawing.icons.get(*icon) {
                        let size = Vec2::new(*width as f32 / 100.0, *height as f32 / 100.0);
                        let area = Rect::from_min_size(Pos2::new(*x as f32 / 100.0, *y as f32 / 100.0), size);
                        icons.push(icon_of(ctx, &mut tessellator, area, found, theme, step));
                    }
                }
                // A closed shape that may be concave, an outline of its own (spec 11.4): filled as the SVG fills it.
                // On pixels too: epaint moves the outline of a shape that it fills when it is under a pixel wide.
                Shape::Poly { points, closed: true, paint } if paint.fill.is_some() && (pixels.is_some() || !convex(points)) => {
                    closed_shape(points.iter().copied(), paint, theme, step, &mut tessellator, &mut mesh);
                }
                // The outline of a block, its points shared by the calls of its function (spec 11.4).
                Shape::Outline { x, y, outline, paint, .. } => {
                    let points = drawing.outlines.get(*outline).map_or(&[][..], Vec::as_slice);
                    closed_shape(points.iter().map(|&(px, py)| (px + x, py + y)), paint, theme, step, &mut tessellator, &mut mesh);
                }
                other => {
                    for painted in geometry(other, theme, scale) {
                        tessellator.tessellate_shape(painted, &mut mesh);
                    }
                }
            }
        }
        Painted { mesh: Arc::new(mesh), texts, icons }
    }

    /// Paints at `origin`, the corner of the drawing on the screen, scaled by `scale` from the step.
    pub fn paint(&self, painter: &egui::Painter, origin: Pos2, scale: f32, zoom: f32, texts: bool) {
        add_mesh(painter, &self.mesh, origin, scale);
        if texts {
            for text in self.texts.iter().filter(|text| text.detail.shown_at(zoom)) {
                if let Some((area, color)) = text.ground {
                    let area = Rect::from_min_size(origin + area.min.to_vec2() * scale, area.size() * scale);
                    painter.rect_filled(area, 0.0, color);
                }
                painter.add(TextShape::new(origin + text.at.to_vec2() * scale, text.galley.clone(), Color32::PLACEHOLDER));
            }
        }
        // Each icon cut to its grid (spec 11.1).
        for icon in &self.icons {
            let corner = origin + icon.area.min.to_vec2() * zoom;
            let clipped = painter.with_clip_rect(Rect::from_min_size(corner, icon.area.size() * zoom).intersect(painter.clip_rect()));
            add_mesh(&clipped, &icon.mesh, corner, scale);
            if texts {
                for text in &icon.texts {
                    clipped.add(TextShape::new(corner + text.at.to_vec2() * scale, text.galley.clone(), Color32::PLACEHOLDER));
                }
            }
        }
    }
}

/// A mesh of the step, moved to `origin` and scaled.
fn add_mesh(painter: &egui::Painter, mesh: &Mesh, origin: Pos2, scale: f32) {
    if mesh.is_empty() {
        return;
    }
    let mut mesh = mesh.clone();
    for vertex in &mut mesh.vertices {
        vertex.pos = origin + vertex.pos.to_vec2() * scale;
    }
    painter.add(Painted2::mesh(mesh));
}

/// A node as a plain rectangle (notation 7).
pub fn coarse_rect(rect: Rect, paint: Paint, theme: Theme, zoom: f32) -> Painted2 {
    let fill = paint.fill.map_or(Color32::TRANSPARENT, |colour| theme.colour(colour));
    let stroke = paint.stroke.map_or(Stroke::NONE, |colour| Stroke::new(paint.width as f32 / 100.0 * zoom, theme.colour(colour)));
    Painted2::Rect(RectShape::new(rect, CornerRadius::ZERO, fill, stroke, StrokeKind::Middle))
}

fn point(x: i64, y: i64, step: f32) -> Pos2 {
    Pos2::new(x as f32 / 100.0 * step, y as f32 / 100.0 * step)
}

fn length(value: i64, step: f32) -> f32 {
    value as f32 / 100.0 * step
}

/// The colours of a paint, a veil at its opacity (notation 6.1), as the SVG paints it.
fn fill_and_stroke(paint: &Paint, theme: Theme, step: f32) -> (Color32, Stroke) {
    let veiled = |color: Color32| if paint.opacity < 100 { color.gamma_multiply(f32::from(paint.opacity) / 100.0) } else { color };
    let fill = paint.fill.map_or(Color32::TRANSPARENT, |colour| veiled(theme.colour(colour)));
    let stroke = paint.stroke.map_or(Stroke::NONE, |colour| Stroke::new(length(paint.width, step), veiled(theme.colour(colour))));
    (fill, stroke)
}

/// A line dashed, on pixels when its points are.
fn dashed(path: &[Pos2], stroke: Stroke, dashes: &[f32], gaps: &[f32], scale: &Scale, out: &mut Vec<Painted2>) {
    let from = out.len();
    Painted2::dashed_line_many_with_offset(path, stroke, dashes, gaps, 0.0, out);
    if let (Some(pixels), Some(drawn)) = (scale.pixels(), out.get_mut(from..)) {
        pixels.dashes(drawn, dashes, gaps);
    }
}

/// The outline of a rectangle dashed, its corners rounded by `radius`, as the SVG dashes it (`stroke-dasharray: 3 2`): a
/// value of a trace that no longer matches its files (notation 6.1), the pill of a hole to come (2.5).
fn dashed_outline(rect: Rect, radius: f32, stroke: Stroke, scale: &Scale, out: &mut Vec<Painted2>) {
    let radius = radius.clamp(0.0, rect.width().min(rect.height()) / 2.0);
    let points: Vec<Pos2> = if radius <= 0.0 {
        vec![rect.left_top(), rect.right_top(), rect.right_bottom(), rect.left_bottom(), rect.left_top()]
    } else {
        // A quarter of a circle at each corner, clockwise from the top right, in steps of 15 degrees.
        let inset = |corner: Pos2, x: f32, y: f32| corner + Vec2::new(x, y) * radius;
        let centres = [
            inset(rect.right_top(), -1.0, 1.0),
            inset(rect.right_bottom(), -1.0, -1.0),
            inset(rect.left_bottom(), 1.0, -1.0),
            inset(rect.left_top(), 1.0, 1.0),
        ];
        let mut points: Vec<Pos2> = centres
            .iter()
            .enumerate()
            .flat_map(|(quarter, &centre)| {
                (0..=6).map(move |step| {
                    let angle = (quarter as f32 - 1.0 + step as f32 / 6.0) * std::f32::consts::FRAC_PI_2;
                    centre + Vec2::new(angle.cos(), angle.sin()) * radius
                })
            })
            .collect();
        points.extend(points.first().copied());
        points
    };
    dashed(&points, stroke, &[3.0 * scale.step], &[2.0 * scale.step], scale, out);
}

/// The shapes of epaint for a shape that is not a text or an icon, as the SVG draws it (`diagram::svg`).
fn geometry(shape: &Shape, theme: Theme, scale: &Scale) -> Vec<Painted2> {
    let step = scale.step;
    match shape {
        Shape::Rect { x, y, width, height, radius, paint } => {
            let (fill, stroke) = fill_and_stroke(paint, theme, step);
            let rect = Rect::from_min_size(point(*x, *y, step), Vec2::new(length(*width, step), length(*height, step)));
            if paint.dashed {
                let mut out =
                    vec![Painted2::Rect(RectShape::new(rect, CornerRadius::from(length(*radius, step)), fill, Stroke::NONE, StrokeKind::Middle))];
                dashed_outline(rect, length(*radius, step), stroke, scale, &mut out);
                return out;
            }
            if scale.pixels().is_some() && *radius == 0 && stroke == Stroke::NONE {
                // Its edges are those of pixels: with nothing to smooth, where epaint would draw a thin one as a line with soft ends.
                let mut mesh = Mesh::default();
                mesh.add_colored_rect(rect, fill);
                return vec![Painted2::mesh(mesh)];
            }
            let radius = CornerRadius::from(length(*radius, step));
            let drawn = |fill: Color32, stroke: Stroke| Painted2::Rect(RectShape::new(rect, radius, fill, stroke, StrokeKind::Middle));
            if scale.pixels().is_some() && fill != Color32::TRANSPARENT && stroke != Stroke::NONE {
                // Apart, or epaint moves the outline when it is under a pixel wide.
                return vec![drawn(fill, Stroke::NONE), drawn(Color32::TRANSPARENT, stroke)];
            }
            vec![drawn(fill, stroke)]
        }
        Shape::Circle { x, y, radius, paint } => {
            let (fill, stroke) = fill_and_stroke(paint, theme, step);
            vec![Painted2::Circle(CircleShape { center: point(*x, *y, step), radius: length(*radius, step), fill, stroke })]
        }
        Shape::Poly { points, closed, paint } => {
            let (fill, stroke) = fill_and_stroke(paint, theme, step);
            let points = points.iter().map(|&(x, y)| point(x, y, step)).collect();
            vec![Painted2::Path(PathShape { points, closed: *closed, fill, stroke: PathStroke::from(stroke) })]
        }
        Shape::Wire { points, style } => wire(points, style, theme, scale),
        Shape::Text { .. } | Shape::Icon { .. } | Shape::Outline { .. } => Vec::new(),
    }
}

/// The points of an orthogonal polyline with its corners rounded as the SVG rounds them: a quadratic curve of radius
/// 6 at most, through the corner.
fn rounded(points: &[(i64, i64)], step: f32) -> Vec<Pos2> {
    let mut out = Vec::with_capacity(points.len() * 4);
    for corner in corners(points) {
        match corner {
            Corner::Point((x, y)) => out.push(point(x, y, step)),
            Corner::Round { from, corner, to } => {
                let (a, c, b) = (point(from.0, from.1, step), point(corner.0, corner.1, step), point(to.0, to.1, step));
                const PARTS: usize = 6;
                for part in 0..=PARTS {
                    let t = part as f32 / PARTS as f32;
                    let u = 1.0 - t;
                    out.push(Pos2::new(u * u * a.x + 2.0 * u * t * c.x + t * t * b.x, u * u * a.y + 2.0 * u * t * c.y + t * t * b.y));
                }
            }
        }
    }
    out
}

/// Dashes in hundredths of a unit, alternately a dash and a gap, as the lengths of the canvas: the dashes, then the gaps.
fn dash_lengths(dashes: &[i64], unit: f32) -> (Vec<f32>, Vec<f32>) {
    let length = |hundredths: i64| hundredths as f32 / 100.0 * unit;
    let dash = dashes.iter().step_by(2).map(|&hundredths| length(hundredths)).collect();
    let gap = dashes.iter().skip(1).step_by(2).map(|&hundredths| length(hundredths)).collect();
    (dash, gap)
}

/// A wire, as its family draws it (notation 4.1): a stroke, the core of a sheath, the ticks of an array, the chevrons of
/// an error; dotted or dashed as the SVG.
fn wire(points: &[(i64, i64)], style: &WireStyle, theme: Theme, scale: &Scale) -> Vec<Painted2> {
    let step = scale.step;
    let path = rounded(points, step);
    let color = theme.color(style.token);
    let stroke = Stroke::new(length(style.width, step), color);
    let unit = step;
    let mut out = Vec::new();
    let (dashes, gaps) = dash_lengths(style.pattern.dashes(), unit);
    if dashes.is_empty() {
        out.push(Painted2::line(path.clone(), stroke));
    } else {
        dashed(&path, stroke, &dashes, &gaps, scale, &mut out);
    }
    if let Some(core) = style.core {
        out.push(Painted2::line(path.clone(), Stroke::new(length(style.core_width(), step), theme.color(core))));
    }
    if style.ticks > 0 {
        // A tick is a dash 1 along, one per dimension, every 8.
        let (dashes, gaps) = dash_lengths(style.tick_dashes(), unit);
        // Across the whole width of the wire: a rung of its color in a sheath, a cut showing the ground otherwise.
        let tick = if style.core.is_some() { color } else { theme.color(style.ground) };
        dashed(&path, Stroke::new(length(style.width, step), tick), &dashes, &gaps, scale, &mut out);
    }
    if style.pattern == Pattern::Beads {
        let radius = length(labcraft_diagram::BEAD, step) / 2.0;
        for (x, y) in labcraft_diagram::beads(points) {
            out.push(Painted2::circle_filled(point(x, y, step), radius, color));
        }
    }
    if style.pattern == Pattern::Chevrons && labcraft_diagram::style::chevron_step() > 0 {
        let thin = Stroke::new(length(labcraft_diagram::CHEVRON_STROKE, step), theme.color(style.ground));
        for [a, b, c] in chevrons(points) {
            out.push(Painted2::line(vec![point(a.0, a.1, step), point(b.0, b.1, step), point(c.0, c.1, step)], thin));
        }
    }
    out
}

/// A text in the family of the notation, its runs in their tokens, left to right in logical order: epaint applies
/// UAX #9 to it (architecture 11.4). A text that a fallback font makes wider than its cells is drawn smaller, whole.
#[expect(clippy::too_many_arguments, reason = "the fields of a text shape")]
fn text(ctx: &egui::Context, (x, y): (i64, i64), size: u32, width: i64, runs: &[Run], detail: Detail, theme: Theme, step: f32) -> Option<Text> {
    if runs.iter().all(|run| run.text.is_empty()) {
        return None;
    }
    let points = size as f32 / 100.0 * step;
    let job = |points: f32| {
        let mut job = LayoutJob { wrap: TextWrapping::no_max_width(), break_on_newline: false, ..LayoutJob::default() };
        job.direction = egui::epaint::text::TextDirection::LeftToRight;
        for run in runs {
            job.append(&run.text, 0.0, TextFormat { font_id: FontId::new(points, family()), color: theme.color(run.token), ..TextFormat::default() });
        }
        job
    };
    let mut galley = ctx.fonts_mut(|fonts| fonts.layout_job(job(points)));
    let cells = length(width, step);
    let drawn = galley.size().x;
    if cells > 0.0 && drawn > cells * 1.02 {
        let smaller = points * cells / drawn;
        galley = ctx.fonts_mut(|fonts| fonts.layout_job(job(smaller)));
    }
    let baseline = galley.rows.first().and_then(|row| Some(row.pos.y + row.row.glyphs.first()?.pos.y)).unwrap_or(points * 0.93);
    Some(Text { at: point(x, y, step) - Vec2::new(0.0, baseline), galley, detail, ground: None })
}

/// The size of a text of an icon, at most twice the larger side of its grid: a larger text shows nothing more in it, and a text
/// of size 100,000 would take the font rasteriser seconds, or make it panic.
const MAX_ICON_TEXT: f64 = 2.0;

/// The most points of a subpath of an icon that gets a dot at each, for round joins.
const ROUND_POINTS: usize = 64;

/// The most dots of one icon: past them, its strokes keep the ends and joins of epaint, so that a hostile icon (4,096
/// segments) costs no more mesh than before.
const MAX_DOTS: usize = 512;

/// An icon tessellated at the step, from the corner of its area: its items in the numbers of its grid, each with its
/// stroke (1.5 without a `width`), ends and joins rounded (spec 11.1) by a dot of the stroke at each point of a line or a path.
fn icon_of(ctx: &egui::Context, tessellator: &mut Tessellator, area: Rect, icon: &IconDrawing, theme: Theme, step: f32) -> Icon {
    let mut mesh = Mesh::default();
    let mut texts = Vec::new();
    // The whole grid scaled to fit the area and centred in it, as the SVG draws its `viewBox` (spec 11.1, notation 3.2):
    // the drawing rounded the area down to a hundredth, which the grid may not fill exactly.
    let (across, down) = (icon.grid.0 as f32, icon.grid.1 as f32);
    let (wide, high) = (area.width() * step, area.height() * step);
    let k = (wide / across).min(high / down);
    if !k.is_finite() || k <= 0.0 {
        return Icon { area, mesh: Arc::new(mesh), texts };
    }
    let offset = Vec2::new(wide - across * k, high - down * k) / 2.0;
    let mut dots = 0;
    let at = |(x, y): (f64, f64)| Pos2::new(x as f32 * k, y as f32 * k) + offset;
    for item in &icon.items {
        let color = theme.color(item.token);
        let stroke = Stroke::new(item.width as f32 / 100.0 * k, color);
        let dot = |center: Pos2| Painted2::Circle(CircleShape { center, radius: stroke.width / 2.0, fill: color, stroke: Stroke::NONE });
        let fill = if item.fill { color } else { Color32::TRANSPARENT };
        let shapes: Vec<Painted2> = match &item.drawn {
            IconDrawn::Rect { x, y, width, height, radius } => {
                let rect = Rect::from_min_size(at((*x, *y)), Vec2::new(*width as f32, *height as f32) * k);
                vec![Painted2::Rect(RectShape::new(rect, CornerRadius::from(*radius as f32 * k), fill, stroke, StrokeKind::Middle))]
            }
            IconDrawn::Circle { x, y, radius } => {
                vec![Painted2::Circle(CircleShape { center: at((*x, *y)), radius: *radius as f32 * k, fill, stroke })]
            }
            IconDrawn::Line { from, to } => {
                let mut shapes = vec![Painted2::line_segment([at(*from), at(*to)], stroke)];
                if dots + 2 <= MAX_DOTS {
                    dots += 2;
                    shapes.extend([dot(at(*from)), dot(at(*to))]);
                }
                shapes
            }
            IconDrawn::Path(segments) => {
                let mut shapes = Vec::new();
                for (points, closed) in subpaths(segments) {
                    let points: Vec<Pos2> = points.into_iter().map(at).collect();
                    // As the SVG fills: every subpath closed for its fill, convex or not; the stroke as written.
                    if item.fill {
                        fill_polygon(&points, color, &mut mesh);
                    }
                    // A dot at each point of a polyline; past `ROUND_POINTS`, a curve flattened, at its ends only, its joins
                    // being smooth already: a hostile icon costs no more.
                    let ends: Vec<Pos2> = if points.len() <= ROUND_POINTS {
                        points.clone()
                    } else {
                        points.first().into_iter().chain(points.last()).copied().collect()
                    };
                    if dots + ends.len() <= MAX_DOTS {
                        dots += ends.len();
                        shapes.extend(ends.into_iter().map(dot));
                    }
                    shapes.push(Painted2::Path(PathShape { points, closed, fill: Color32::TRANSPARENT, stroke: PathStroke::from(stroke) }));
                }
                shapes
            }
            IconDrawn::Text { x, y, size } => {
                let IconShape::Text { runs, .. } = &item.shape else { continue };
                // At most twice the larger side of its grid.
                let largest = f64::from(icon.grid.0.max(icon.grid.1));
                let points = (size.clamp(0.0, MAX_ICON_TEXT * largest) as f32) * k;
                if points.is_nan() || points <= 0.0 {
                    continue;
                }
                let mut job = LayoutJob { wrap: TextWrapping::no_max_width(), break_on_newline: false, ..LayoutJob::default() };
                job.direction = egui::epaint::text::TextDirection::LeftToRight;
                for run in runs {
                    job.append(
                        &run.text,
                        0.0,
                        TextFormat { font_id: FontId::new(points, family()), color: theme.color(run.token), ..TextFormat::default() },
                    );
                }
                let galley = ctx.fonts_mut(|fonts| fonts.layout_job(job));
                let baseline = galley.rows.first().and_then(|row| Some(row.pos.y + row.row.glyphs.first()?.pos.y)).unwrap_or(0.0);
                let corner = at((*x, *y)) - Vec2::new(galley.size().x / 2.0, baseline);
                texts.push(Text { at: corner, galley, detail: Detail::Label, ground: None });
                Vec::new()
            }
        };
        for shape in shapes {
            tessellator.tessellate_shape(shape, &mut mesh);
        }
    }
    Icon { area, mesh: Arc::new(mesh), texts }
}

/// A closed polygon, filled as the SVG fills it whether it is convex or not, and stroked.
fn closed_shape(points: impl Iterator<Item = (i64, i64)>, paint: &Paint, theme: Theme, step: f32, tessellator: &mut Tessellator, mesh: &mut Mesh) {
    let (fill, stroke) = fill_and_stroke(paint, theme, step);
    let raw: Vec<(i64, i64)> = points.collect();
    let points: Vec<Pos2> = raw.iter().map(|&(x, y)| point(x, y, step)).collect();
    if fill != Color32::TRANSPARENT {
        if convex(&raw) {
            let shape = PathShape { points: points.clone(), closed: true, fill, stroke: PathStroke::NONE };
            tessellator.tessellate_shape(Painted2::Path(shape), mesh);
        } else {
            fill_polygon(&points, fill, mesh);
        }
    }
    if stroke != Stroke::NONE {
        let shape = PathShape { points, closed: true, fill: Color32::TRANSPARENT, stroke: PathStroke::from(stroke) };
        tessellator.tessellate_shape(Painted2::Path(shape), mesh);
    }
}

/// Whether a closed polygon turns one way only, which epaint fills, smoothing its edges.
fn convex(points: &[(i64, i64)]) -> bool {
    let count = points.len();
    let mut sign = 0_i128;
    for index in 0..count {
        let (Some(a), Some(b), Some(c)) = (points.get(index), points.get((index + 1) % count), points.get((index + 2) % count)) else { return false };
        let turn = i128::from(b.0 - a.0) * i128::from(c.1 - b.1) - i128::from(b.1 - a.1) * i128::from(c.0 - b.0);
        if turn != 0 {
            if sign != 0 && turn.signum() != sign {
                return false;
            }
            sign = turn.signum();
        }
    }
    true
}

/// The most ear-clipping steps and reflex-corner checks [`fill_polygon`] runs before falling back to a fan,
/// so a hostile icon cannot freeze the window.
pub(crate) const MAX_EAR_CHECKS: usize = 4_000_000;

/// The fill of a polygon, as the SVG fills it (non-zero for a simple polygon): cut into triangles one ear at a time,
/// indexing reflex corners by x so large outlines stay fast.
pub(crate) fn fill_polygon(points: &[Pos2], color: Color32, mesh: &mut Mesh) {
    let _ = fill_polygon_bounded(points, color, mesh, MAX_EAR_CHECKS);
}

pub(crate) fn fill_polygon_bounded(points: &[Pos2], color: Color32, mesh: &mut Mesh, max_checks: usize) -> usize {
    let n = points.len();
    if n < 3 {
        return 0;
    }
    let base = u32::try_from(mesh.vertices.len()).unwrap_or(u32::MAX);
    for point in points {
        mesh.colored_vertex(*point, color);
    }
    let area: f32 = points.iter().zip(points.iter().cycle().skip(1)).map(|(a, b)| a.x * b.y - b.x * a.y).sum();
    let (mut prev, mut next) = (vec![0; n], vec![0; n]);
    for i in 0..n {
        let (p, nx) = if area < 0.0 { ((i + 1) % n, (i + n - 1) % n) } else { ((i + n - 1) % n, (i + 1) % n) };
        if let Some(slot) = prev.get_mut(i) {
            *slot = p;
        }
        if let Some(slot) = next.get_mut(i) {
            *slot = nx;
        }
    }
    let at = |index: usize| points.get(index).copied().unwrap_or(Pos2::ZERO);
    let neighbor = |links: &[usize], index: usize| links.get(index).copied().unwrap_or(0);
    let cross = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
    let by_x = |i: usize, j: usize| at(i).x.total_cmp(&at(j).x).then_with(|| i.cmp(&j));
    let mut is_reflex: Vec<bool> = (0..n).map(|i| cross(at(neighbor(&prev, i)), at(i), at(neighbor(&next, i))) <= 0.0).collect();
    let mut reflex: Vec<usize> = (0..n).filter(|&i| is_reflex.get(i).copied().unwrap_or(false)).collect();
    reflex.sort_by(|&i, &j| by_x(i, j));
    let drop_reflex = |idx: usize, is_reflex: &mut [bool], reflex: &mut Vec<usize>| {
        if let Some(flag) = is_reflex.get_mut(idx)
            && *flag
        {
            *flag = false;
            if let Ok(pos) = reflex.binary_search_by(|&item| by_x(item, idx)) {
                reflex.remove(pos);
            }
        }
    };
    let mut remaining = n;
    let mut cursor = 0;
    let mut skipped = 0;
    let mut checks = 0usize;
    while remaining > 3 && skipped < remaining && checks < max_checks {
        checks += 1;
        let (a, b, c) = (neighbor(&prev, cursor), cursor, neighbor(&next, cursor));
        let (pa, pb, pc) = (at(a), at(b), at(c));
        let is_ear = if cross(pa, pb, pc) <= 0.0 {
            false
        } else {
            let min_x = pa.x.min(pb.x).min(pc.x);
            let max_x = pa.x.max(pb.x).max(pc.x);
            let min_y = pa.y.min(pb.y).min(pc.y);
            let max_y = pa.y.max(pb.y).max(pc.y);
            let start = reflex.partition_point(|&other| at(other).x < min_x);
            !reflex.get(start..).unwrap_or(&[]).iter().take_while(|&&other| at(other).x <= max_x).any(|&other| {
                if checks >= max_checks {
                    return true;
                }
                checks += 1;
                if other == a || other == b || other == c {
                    return false;
                }
                let p = at(other);
                if p == pa || p == pb || p == pc {
                    return false;
                }
                p.y >= min_y && p.y <= max_y && cross(pa, pb, p) >= 0.0 && cross(pb, pc, p) >= 0.0 && cross(pc, pa, p) >= 0.0
            })
        };
        if checks >= max_checks {
            break;
        }
        if is_ear {
            add_triangle(mesh, base, [a, b, c]);
            if let Some(slot) = next.get_mut(a) {
                *slot = c;
            }
            if let Some(slot) = prev.get_mut(c) {
                *slot = a;
            }
            drop_reflex(b, &mut is_reflex, &mut reflex);
            if cross(at(neighbor(&prev, a)), pa, pc) > 0.0 {
                drop_reflex(a, &mut is_reflex, &mut reflex);
            }
            if cross(pa, pc, at(neighbor(&next, c))) > 0.0 {
                drop_reflex(c, &mut is_reflex, &mut reflex);
            }
            remaining -= 1;
            skipped = 0;
            cursor = c;
        } else {
            skipped += 1;
            cursor = c;
        }
    }
    // Emit the last triangle, or cut what remains as a fan if the polygon crosses itself or hits the work bound.
    let first = cursor;
    let mut b = neighbor(&next, first);
    for _ in 2..remaining {
        let c = neighbor(&next, b);
        add_triangle(mesh, base, [first, b, c]);
        b = c;
    }
    checks
}

fn add_triangle(mesh: &mut Mesh, base: u32, corners: [usize; 3]) {
    let [a, b, c] = corners.map(|corner| base.saturating_add(u32::try_from(corner).unwrap_or(u32::MAX)));
    mesh.add_triangle(a, b, c);
}

/// The subpaths of a path, each its points, its curves flattened, and whether it closes.
pub(crate) fn subpaths(segments: &[PathSegment]) -> Vec<(Vec<(f64, f64)>, bool)> {
    const PARTS: usize = 12;
    let mut out: Vec<(Vec<(f64, f64)>, bool)> = Vec::new();
    let mut current: Vec<(f64, f64)> = Vec::new();
    let mut start = (0.0, 0.0);
    let mut at = (0.0, 0.0);
    let flush = |current: &mut Vec<(f64, f64)>, out: &mut Vec<(Vec<(f64, f64)>, bool)>, closed: bool| {
        if current.len() > 1 {
            out.push((std::mem::take(current), closed));
        } else {
            current.clear();
        }
    };
    for segment in segments {
        match *segment {
            PathSegment::Move(to) => {
                flush(&mut current, &mut out, false);
                current.push(to);
                (start, at) = (to, to);
            }
            PathSegment::Line(to) => {
                if current.is_empty() {
                    current.push(at);
                }
                current.push(to);
                at = to;
            }
            PathSegment::Cubic(c1, c2, to) => {
                if current.is_empty() {
                    current.push(at);
                }
                let from = at;
                for part in 1..=PARTS {
                    let t = part as f64 / PARTS as f64;
                    let u = 1.0 - t;
                    let mix = |a: f64, b: f64, c: f64, d: f64| u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d;
                    current.push((mix(from.0, c1.0, c2.0, to.0), mix(from.1, c1.1, c2.1, to.1)));
                }
                at = to;
            }
            PathSegment::Quadratic(control, to) => {
                if current.is_empty() {
                    current.push(at);
                }
                let from = at;
                for part in 1..=PARTS {
                    let t = part as f64 / PARTS as f64;
                    let u = 1.0 - t;
                    let mix = |a: f64, b: f64, c: f64| u * u * a + 2.0 * u * t * b + t * t * c;
                    current.push((mix(from.0, control.0, to.0), mix(from.1, control.1, to.1)));
                }
                at = to;
            }
            PathSegment::Arc { center, radii, rotation, start: angle, delta } => {
                if current.is_empty() {
                    current.push(at);
                }
                let (sin, cos) = rotation.sin_cos();
                let parts = ((delta.abs() / std::f64::consts::FRAC_PI_2).ceil() as usize).max(1) * PARTS / 2;
                for part in 1..=parts {
                    let theta = angle + delta * part as f64 / parts as f64;
                    let (s, c) = theta.sin_cos();
                    current.push((center.0 + radii.0 * cos * c - radii.1 * sin * s, center.1 + radii.0 * sin * c + radii.1 * cos * s));
                }
                at = current.last().copied().unwrap_or(at);
            }
            PathSegment::Close => {
                flush(&mut current, &mut out, true);
                at = start;
            }
        }
    }
    flush(&mut current, &mut out, false);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A pass of `ctx` in which the painter begins with `key`: whether what it kept is still there.
    fn kept_after_pass(ctx: &egui::Context, painter: &mut Painter, key: Key) -> bool {
        let mut kept = false;
        let output = ctx.run_ui(egui::RawInput::default(), |ui| {
            painter.begin(ui.ctx(), key);
            kept = painter.loose.is_some();
            painter.loose = Some(Arc::new(Painted { mesh: Arc::new(Mesh::default()), texts: Vec::new(), icons: Vec::new() }));
        });
        output.drop_without_applying_deltas();
        kept
    }

    /// egui empties its atlas when the options of the text change, as between its light and its dark theme, at the
    /// pass after: the galleys kept would point into an empty atlas, the texts gone until the zoom changes.
    #[test]
    fn the_galleys_go_when_the_options_of_the_text_change() {
        let ctx = egui::Context::default();
        ctx.set_theme(egui::Theme::Light);
        let key = Key { generation: 1, theme: Theme::Light, step: 1, pixels: 1, whole: false, coarse: false };
        let mut painter = Painter::default();
        assert!(!kept_after_pass(&ctx, &mut painter, key), "nothing kept yet");
        assert!(kept_after_pass(&ctx, &mut painter, key), "kept while nothing changes");
        // The host changes its theme; the key of the canvas is the same, as when the app passes its own theme.
        ctx.set_theme(egui::Theme::Dark);
        assert!(!kept_after_pass(&ctx, &mut painter, key), "the atlas was emptied");
        assert!(kept_after_pass(&ctx, &mut painter, key));
    }
}
