//! The grid of `Palette` (ide.md 4), the view "blocks and names": one piece for its two contents, the functions the
//! project can call and the kinds of the elements of the panel. Each cell is a drawing with its name under it; the menu …
//! chooses it or the list.

use kit_i18n::tl;

/// The room around a drawing in its cell, the height of its name under it, and the size of that name.
const MARGIN: f32 = 6.0;
const NAME: f32 = 16.0;
const NAME_SIZE: f32 = 11.0;

/// The menu … of the views of `Palette`: the grid, "Blocks and names", or "List". `list`: the list is chosen.
pub fn views(ui: &mut egui::Ui, list: &mut bool) {
    ui.menu_button("…", |ui| {
        if ui.radio(!*list, tl!("Blocks and names")).clicked() {
            *list = false;
            ui.close();
        }
        if ui.radio(*list, tl!("List")).clicked() {
            *list = true;
            ui.close();
        }
    });
}

/// A cell of the grid: a drawing of `drawing` points, which `paint` paints from its corner, and `name` under it; as wide
/// as the name when the name is wider, and never wider than the grid, where the name is cut: its hover says it. `sense`: a drag, for a cell that a drag adds, which the AccessKit tree has as a
/// button named after it; else the pointer over it alone, a label.
pub fn cell(
    ui: &mut egui::Ui,
    drawing: egui::Vec2,
    name: &str,
    sense: egui::Sense,
    paint: impl FnOnce(&egui::Painter, egui::Pos2),
) -> egui::Response {
    let color = ui.visuals().text_color();
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), egui::FontId::proportional(NAME_SIZE), color);
    job.wrap = egui::text::TextWrapping::truncate_at_width((ui.max_rect().width() - 2.0 * MARGIN).max(drawing.x));
    let galley = ui.painter().layout_job(job);
    let size = egui::vec2(drawing.x.max(galley.size().x) + 2.0 * MARGIN, drawing.y + NAME + 2.0 * MARGIN);
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if ui.is_rect_visible(rect) {
        let painter = ui.painter_at(rect);
        if response.hovered() {
            painter.rect_filled(rect, 4.0, ui.visuals().widgets.hovered.weak_bg_fill);
        }
        paint(&painter, egui::pos2(rect.center().x - drawing.x / 2.0, rect.min.y + MARGIN));
        let under = egui::pos2(rect.center().x - galley.size().x / 2.0, rect.max.y - MARGIN - galley.size().y);
        painter.galley(under, galley, color);
    }
    let role = if sense.senses_drag() { egui::Role::Button } else { egui::Role::Label };
    response.widget_info(|| egui::WidgetInfo::labeled(role, true, name));
    response
}
