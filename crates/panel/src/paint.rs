//! The one painter of the panel: display lists into egui shapes (`docs/architecture.md`, 13.4).

use egui::epaint::{CircleShape, CornerRadius, PathShape, RectShape, StrokeKind};
use egui::text::{LayoutJob, TextFormat, TextWrapping};
use egui::{Align2, Color32, FontFamily, FontId, Painter, Pos2, Rect, pos2, vec2};

use crate::Theme;
use crate::list::{Align, Area, Point, Shape, Stroke, Token};

/// Whether the fonts of the host have the face of the panels: epaint panics on a family with no face, so a host without
/// its fonts yet draws no text, and never crashes.
pub fn has_fonts(painter: &Painter) -> bool {
    painter.ctx().fonts(|fonts| fonts.definitions().families.get(&FontFamily::Proportional).is_some_and(|faces| !faces.is_empty()))
}

/// Paints a display list with the top-left corner of its box at `origin`; its texts only when the fonts are there
/// ([`has_fonts`]).
pub fn paint(painter: &Painter, origin: Pos2, shapes: &[Shape], (theme, texts): (Theme, bool)) {
    let at = |p: Point| origin + vec2(p.x, p.y);
    let rect = |a: Area| Rect::from_min_size(at(Point { x: a.x, y: a.y }), vec2(a.width, a.height));
    let line = |s: Stroke| egui::Stroke::new(s.width, theme.color(s.token));
    let paints = |fill: &Option<Token>, stroke: &Option<Stroke>| {
        (fill.map_or(Color32::TRANSPARENT, |token| theme.color(token)), stroke.map_or(egui::Stroke::NONE, line))
    };
    for shape in shapes {
        match shape {
            Shape::Rect { area, radius, fill, stroke } => {
                let (fill, stroke) = paints(fill, stroke);
                painter.add(RectShape::new(rect(*area), corner(*radius), fill, stroke, StrokeKind::Inside));
            }
            Shape::Circle { center, radius, fill, stroke } => {
                let (fill, stroke) = paints(fill, stroke);
                painter.add(CircleShape { center: at(*center), radius: *radius, fill, stroke });
            }
            Shape::Line { from, to, stroke } => {
                painter.line_segment([at(*from), at(*to)], line(*stroke));
            }
            Shape::Polyline { points, stroke } => {
                painter.add(PathShape::line(points.iter().map(|p| at(*p)).collect(), line(*stroke)));
            }
            Shape::Text { anchor, align, size, token, text, width, caret } if texts => {
                label(painter, (at(*anchor), *align), (*size, theme.color(token)), text, (*width, *caret));
            }
            Shape::Text { .. } => {}
        }
    }
}

fn corner(radius: f32) -> CornerRadius {
    CornerRadius::same(radius.clamp(0.0, 255.0).round() as u8)
}

/// One line of text, cut with `…` at its width, its anchor on the middle of its height.
fn label(painter: &Painter, (anchor, align): (Pos2, Align), (size, color): (f32, Color32), text: &str, (width, caret): (f32, bool)) {
    let mut job = LayoutJob::single_section(text.to_owned(), TextFormat { font_id: FontId::proportional(size), color, ..TextFormat::default() });
    job.wrap = TextWrapping { max_width: width.max(1.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    let galley = painter.layout_job(job);
    let placement = match align {
        Align::Start => Align2::LEFT_CENTER,
        Align::Middle => Align2::CENTER_CENTER,
        Align::End => Align2::RIGHT_CENTER,
    };
    let placed = placement.anchor_size(anchor, galley.size());
    if caret {
        let x = placed.right() + 1.0;
        let half = size * 0.6;
        painter.line_segment([pos2(x, anchor.y - half), pos2(x, anchor.y + half)], egui::Stroke::new(1.0, color));
    }
    painter.galley(placed.min, galley, color);
}
