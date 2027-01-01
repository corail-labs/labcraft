//! The centre of the window with no tab open (ide.md 2): how to open a function, and the three commands that lead to one.

use craft_keymap::{CommandRef, Keymap};
use egui::RichText;
use kit_i18n::{tf, tl};
use kit_shell::key::Hover;

use crate::{keys, table};

/// What it says and does, in order.
const ACTIONS: &[&str] = &["function.create", keys::PALETTE, keys::HOME];

/// The height that it takes.
pub(crate) const HEIGHT: f32 = 140.0;

/// Shows it in the middle of `ui`; the command chosen.
pub(crate) fn show(ui: &mut egui::Ui, keymap: &Keymap) -> Option<&'static str> {
    let mut chosen = None;
    ui.vertical_centered(|ui| {
        ui.add_space(((ui.available_height() - HEIGHT) / 2.0).max(0.0));
        ui.label(RichText::new(tl!("No tab open")).strong());
        ui.label(RichText::new(tf!("Double click a function in {project} to open it", project = tl!("Project"))).weak());
        ui.add_space(12.0);
        for id in ACTIONS {
            let key = keys::key_of(keymap, &CommandRef::new(*id));
            if Hover::of_key(key.as_deref()).on(ui.link(table::name(id))).clicked() {
                chosen = Some(*id);
            }
        }
    });
    chosen
}
