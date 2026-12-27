//! The room of a dialog and of its last row: it stays in its window, which may be as narrow as a column (ide.md 9).

/// The room kept between a dialog and the edges of its window, its margins included.
const AROUND: f32 = 32.0;

/// The width of a dialog that is `most` wide where the window has the room.
pub fn width(ctx: &egui::Context, most: f32) -> f32 {
    most.min(ctx.content_rect().width() - AROUND).max(0.0)
}

/// Under this width, what a dialog has side by side goes one under the other.
const NARROW: f32 = 400.0;

/// Whether the dialog that `ui` draws is in a window as narrow as a column.
pub fn is_narrow(ui: &egui::Ui) -> bool {
    ui.available_width() < NARROW
}

/// A side of the last row of a dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Start,
    End,
}

/// The last row of a dialog: `add` puts the buttons of each side, those of the end with the main one first, which is the last
/// of the row. In a narrow window each has a line, the main one first.
pub fn buttons(ui: &mut egui::Ui, mut add: impl FnMut(&mut egui::Ui, Side)) {
    if is_narrow(ui) {
        ui.vertical(|ui| {
            add(ui, Side::End);
            add(ui, Side::Start);
        });
        return;
    }
    ui.horizontal(|ui| {
        add(ui, Side::Start);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| add(ui, Side::End));
    });
}
