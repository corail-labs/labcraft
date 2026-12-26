//! The header of a panel that has no tab (ide.md 2): its ground, its name, and a menu ⋮ of its own actions, which a right
//! click opens too. The header may be dragged: the host makes of it a move of the panel.

use egui::{Rect, Sense, Vec2};

use crate::icon::{self, Icon};
use crate::theme::{RADIUS, Tokens};

/// The height of a header.
const HEIGHT: f32 = 34.0;

/// What the header leaves to the host.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// The room of the panel, under the header and inside its border.
    pub body: Rect,
    /// A drag of the header started, from this widget.
    pub dragged: Option<egui::Id>,
}

/// A `+` of the header, before its menu.
pub struct Add<'a> {
    /// What it adds, on hover.
    pub hover: &'a str,
    /// Draws the rows of its menu.
    pub rows: &'a mut dyn FnMut(&mut egui::Ui),
}

/// Draws the ground and the header of the panel `title` in the whole of `ui`. `rows` draws the rows of its menu.
pub fn show(ui: &mut egui::Ui, title: &str, add: Option<Add<'_>>, mut rows: impl FnMut(&mut egui::Ui)) -> Shown {
    let room = ui.max_rect();
    let tokens = Tokens::of(ui.ctx());
    ui.painter().rect(room, f32::from(RADIUS), tokens.chrome, egui::Stroke::new(1.0, tokens.border), egui::StrokeKind::Inside);
    let band = Rect::from_min_size(room.min, Vec2::new(room.width(), HEIGHT));
    let response = ui.interact(band, ui.scope_id().with(("header", title)), Sense::click_and_drag());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Heading, true, title));
    let button = Rect::from_center_size(egui::pos2(band.right() - 18.0, band.center().y), Vec2::splat(ui.spacing().interact_size.y));
    let plus = button.translate(Vec2::new(-button.width() - 2.0, 0.0));
    let end = if add.is_some() { plus.left() } else { button.left() };
    let text = Rect::from_min_max(egui::pos2(band.left() + 12.0, band.top()), egui::pos2(end - 4.0, band.bottom()));
    let label = egui::Label::new(egui::RichText::new(title).strong()).truncate().selectable(false).sense(Sense::empty());
    ui.new_child(egui::UiBuilder::new().max_rect(text).layout(egui::Layout::left_to_right(egui::Align::Center))).add(label);
    if let Some(add) = add {
        let mut place = ui.new_child(egui::UiBuilder::new().max_rect(plus));
        let opens = icon::button(&mut place, Icon::Add, true, add.hover);
        egui::Popup::menu(&opens).show(add.rows);
    }
    let mut place = ui.new_child(egui::UiBuilder::new().max_rect(button));
    let menu = icon::button(&mut place, Icon::Menu, true, &format!("Menu of {title}"));
    egui::Popup::menu(&menu).show(&mut rows);
    response.context_menu(&mut rows);
    let dragged = response.drag_started_by(egui::PointerButton::Primary).then_some(response.id);
    Shown { body: Rect::from_min_max(egui::pos2(room.left(), band.bottom()), room.max).shrink(1.0), dragged }
}
