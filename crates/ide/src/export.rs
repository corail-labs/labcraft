//! The dialog `Export the diagram` (ide.md 2): the theme of the picture, and whether it shows the values of the last run. The app
//! then asks where the file goes, and the session writes it.

use egui::RichText;
use kit_shell::dialog::{Side, buttons, width};
use labcraft_engine::view::export::Export;

/// The dialog, open on a function or not.
#[derive(Debug, Default)]
pub struct Dialog {
    function: Option<String>,
    /// The canvas shows the values of a run over the function.
    has_values: bool,
    values: bool,
}

impl Dialog {
    pub fn open(&mut self, function: &str, has_values: bool) {
        *self = Dialog { function: Some(function.to_owned()), has_values, values: has_values };
    }

    /// Shows the dialog while it is open: the function to export, and how, once the user asks. `dark`: the theme, kept for the next one.
    pub fn show(&mut self, ctx: &egui::Context, dark: &mut bool) -> Option<(String, Export)> {
        let function = self.function.clone()?;
        let (mut asked, mut close) = (false, false);
        let modal = egui::Modal::new(egui::Id::unique("ide-export")).show(ctx, |ui| {
            ui.set_width(width(ctx, 420.0));
            ui.label(RichText::new("Export the diagram").strong().size(16.0));
            ui.label(RichText::new(format!("The whole of `{function}` in an SVG file, every arm of its structures drawn.")).weak());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label("Theme");
                ui.radio_value(dark, false, "Light");
                ui.radio_value(dark, true, "Dark");
            });
            ui.add_enabled(self.has_values, egui::Checkbox::new(&mut self.values, "Values of the last run"))
                .on_disabled_hover_text("The diagram shows no values of a run now");
            ui.add_space(6.0);
            buttons(ui, |ui, side| match side {
                Side::Start => close = ui.button("Cancel").clicked(),
                Side::End => asked = ui.button("Export…").clicked(),
            });
        });
        if asked || close || modal.should_close() {
            self.function = None;
        }
        asked.then_some((function, Export { dark: *dark, values: self.values }))
    }
}
