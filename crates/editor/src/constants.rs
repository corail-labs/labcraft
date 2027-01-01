//! The constants of the palette (`docs/ide.md` 4): one dragged onto the canvas is a named constant where it is
//! dropped.

use crate::{Canvas, Frame, Input, Intent, frames};
use egui::{Id, LayerId, Order, Pos2, Response, Vec2};
use kit_i18n::tl;

/// A constant of the palette, and what its drag carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConstantKind {
    Number,
    Text,
    Boolean,
    Array,
}

impl ConstantKind {
    /// In the order of the palette.
    pub const ALL: [ConstantKind; 4] = [ConstantKind::Number, ConstantKind::Text, ConstantKind::Boolean, ConstantKind::Array];

    /// The name of its tile, in the language shown.
    pub fn word(self) -> &'static str {
        match self {
            ConstantKind::Number => tl!("number"),
            ConstantKind::Text => tl!("text"),
            ConstantKind::Boolean => tl!("true / false"),
            ConstantKind::Array => tl!("array"),
        }
    }

    /// The value it has when dropped, as the source writes it *(proposed)*. The array has an element: nothing would
    /// say the type of an empty one (`LC3019`).
    pub fn first_value(self) -> &'static str {
        match self {
            ConstantKind::Number => "0.0",
            ConstantKind::Text => "\"\"",
            ConstantKind::Boolean => "false",
            ConstantKind::Array => "[0.0]",
        }
    }
}

/// The size of the dashed box that follows the pointer, in units of the diagram *(proposed)*.
const GHOST: Vec2 = Vec2::new(48.0, 24.0);

impl Canvas {
    /// A constant of the palette dragged over the canvas: a dashed box with its first value, and the constant where
    /// it is dropped. A terminal or a wire under the pointer takes nothing.
    pub(crate) fn constant_drop(&mut self, response: &Response, frame: &Frame, input: &mut Input) {
        let Some(kind) = egui::DragAndDrop::payload::<ConstantKind>(&frame.ctx).map(|kind| *kind) else { return };
        let rect = frame.rect;
        let Some(pointer) = frame.ctx.pointer_latest_pos().filter(|at| rect.contains(*at)) else { return };
        let (zoom, origin) = (self.viewport.zoom, self.viewport.origin);
        let unit = (origin + (pointer - rect.min) / zoom).to_pos2();
        let visible = |within: Option<usize>| frame.visible(within);
        let (within, _, body) = self.frame_body(&frame.drawing, &visible, unit);
        let at = frames::snapped(&frame.drawing, body, unit - GHOST / 2.0);
        if response.dnd_release_payload::<ConstantKind>().is_some() {
            input.intents.push(Intent::DropConstant { kind, at, within });
            return;
        }
        let inside = frame.drawing.bodies.get(body).map_or(Vec2::ZERO, |body| Vec2::new(body.origin.0 as f32, body.origin.1 as f32) / 100.0);
        let corner: Pos2 = rect.min + (Vec2::new(at.0 as f32, at.1 as f32) + inside - origin) * zoom;
        let area = egui::Rect::from_min_size(corner, GHOST * zoom);
        let layer = LayerId::new(Order::Foreground, Id::unique("labcraft-constant-ghost"));
        let painter = frame.ctx.layer_painter(layer).with_clip_rect(rect);
        let color = frame.theme.color("select.stroke");
        let outline = [area.left_top(), area.right_top(), area.right_bottom(), area.left_bottom(), area.left_top()];
        painter.add(egui::Shape::dashed_line(&outline, egui::Stroke::new(2.0, color), 6.0, 4.0));
        let font = egui::FontId::proportional((12.0 * zoom).clamp(9.0, 18.0));
        painter.text(area.center(), egui::Align2::CENTER_CENTER, kind.first_value(), font, color);
    }
}
