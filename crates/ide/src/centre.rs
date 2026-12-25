//! The centre of the window with no tab open (ide.md 2): how to open a function, and the three commands that lead to one.

use craft_keymap::{CommandRef, Keymap};
use egui::RichText;

use crate::keys;

/// What it says and does, in order.
const ACTIONS: &[(&str, &str)] = &[("function.create", "New function…"), (keys::PALETTE, "Command palette…"), (keys::HOME, "Start page")];

/// The height that it takes.
pub(crate) const HEIGHT: f32 = 140.0;

/// Shows it in the middle of `ui`; the command chosen.
pub(crate) fn show(ui: &mut egui::Ui, keymap: &Keymap) -> Option<&'static str> {
    let mut chosen = None;
    ui.vertical_centered(|ui| {
        ui.add_space(((ui.available_height() - HEIGHT) / 2.0).max(0.0));
        ui.label(RichText::new("No tab open").strong());
        ui.label(RichText::new("Double click a function in Project to open it").weak());
        ui.add_space(12.0);
        for (id, label) in ACTIONS {
            let key = keys::key_of(keymap, &CommandRef::new(*id));
            let link = ui.link(*label);
            let link = if let Some(key) = key { link.on_hover_text(key) } else { link };
            if link.clicked() {
                chosen = Some(*id);
            }
        }
    });
    chosen
}
