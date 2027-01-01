//! The line between the two views of a split (ide.md 3, #627): dragged, it gives one view more room than the other; a
//! double-click on it gives back the halves.

use kit_i18n::{en, text};
use labcraft_engine::view::window::HALVES;

/// The least width of each view of a split, in pixels (ide.md 3, *(proposed)*).
pub const LEAST: f32 = 160.0;
/// The width of the line that the pointer takes, between the two views.
pub const GRIP: f32 = 6.0;
/// The name of the line, for AccessKit and the tests of the window.
pub const LABEL: &str = en!("Divider of the split");

/// What the user did with the line at this frame: the share of the first view of the split, as `view.set_view` takes
/// it in `divider`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Moved {
    Nothing,
    /// The drag goes on: the window shows the line there, and asks nothing yet.
    Dragging(f64),
    /// The drag ended, or a double-click put it back at the halves: the window asks the session for it.
    To(f64),
}

/// The width of the first view of a split whose two views share `room`: its `share`, but each view at least [`LEAST`]
/// wide, and the halves when `room` is too narrow for both (ide.md 3).
pub fn first_width(room: f32, share: f64) -> f32 {
    if room < 2.0 * LEAST {
        return room / 2.0;
    }
    let wanted = share as f32 * room;
    wanted.clamp(LEAST, room - LEAST)
}

/// The places of a split drawn in `rect`, the first view given `share` of it: the first view, the line, the second view.
pub fn places(rect: egui::Rect, share: f64) -> [egui::Rect; 3] {
    let room = (rect.width() - GRIP).max(0.0);
    let line = rect.left() + first_width(room, share);
    [
        egui::Rect::from_min_max(rect.min, egui::pos2(line, rect.bottom())),
        egui::Rect::from_min_max(egui::pos2(line, rect.top()), egui::pos2(line + GRIP, rect.bottom())),
        egui::Rect::from_min_max(egui::pos2(line + GRIP, rect.top()), rect.max),
    ]
}

/// The line `grip` between the two views of a split drawn in `rect` ([`places`]), once the views are drawn, so that it
/// takes the pointer before them: what the user did with it.
pub fn line(ui: &mut egui::Ui, id: egui::Id, rect: egui::Rect, grip: egui::Rect) -> Moved {
    let room = (rect.width() - GRIP).max(0.0);
    let response = ui.interact(grip, id, egui::Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Splitter, true, text(LABEL)));
    // The share where the pointer holds the line, each view kept at its least width; to a ten-thousandth, which a JSON
    // number of the web page carries back unchanged and `view.get_state` shows short. A tab too narrow for both views
    // shows the halves whatever the share: a drag there moves nothing, and keeps the share for a wider tab.
    let held = || {
        let pointer = response.interact_pointer_pos()?;
        if room < 2.0 * LEAST {
            return None;
        }
        let share = f64::from(first_width(room, f64::from((pointer.x - GRIP / 2.0 - rect.left()) / room)) / room);
        Some(((share * 10_000.0).round() / 10_000.0).clamp(0.0001, 0.9999))
    };
    let moved = if response.double_clicked() {
        Moved::To(HALVES)
    } else if response.drag_stopped() {
        held().map_or(Moved::Nothing, Moved::To)
    } else if response.dragged() {
        held().map_or(Moved::Nothing, Moved::Dragging)
    } else {
        Moved::Nothing
    };
    let active = response.hovered() || response.dragged();
    if active {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let visuals = ui.visuals();
    let stroke = if active {
        egui::Stroke::new(2.0, visuals.selection.bg_fill)
    } else {
        egui::Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color)
    };
    ui.painter().vline(grip.center().x, grip.y_range(), stroke);
    moved
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_view_keeps_its_least_width_and_a_narrow_tab_gives_the_halves() {
        // 1,000 pixels: the share as asked, else 160 from either side.
        assert_eq!(first_width(1000.0, 0.3), 300.0);
        assert_eq!(first_width(1000.0, 0.05), 160.0);
        assert_eq!(first_width(1000.0, 0.95), 840.0);
        // Exactly room for both at their least: either share gives 160 each.
        assert_eq!(first_width(320.0, 0.1), 160.0);
        // Too narrow for both: the halves, whatever the share.
        assert_eq!(first_width(300.0, 0.9), 150.0);
    }
}
