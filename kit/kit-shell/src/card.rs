//! A card over the window: the name of a thing, one line on it, and its address on the web (About, ide.md 2).

use egui::RichText;

/// What a card says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub label: String,
    pub line: String,
    /// Its page on the web, which a button opens.
    pub link: String,
}

/// The card, open or not.
#[derive(Debug, Default)]
pub struct Card {
    shown: Option<Note>,
}

impl Card {
    pub fn open(&mut self, note: Note) {
        self.shown = Some(note);
    }

    pub fn is_open(&self) -> bool {
        self.shown.is_some()
    }

    /// Shows the card when one is open; the link to open in the browser, when its button was clicked.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<String> {
        let note = self.shown.as_ref()?;
        let mut follow = None;
        let mut close = false;
        let modal = egui::Modal::new(egui::Id::unique("kit-shell-card")).show(ctx, |ui| {
            ui.set_max_width(crate::dialog::width(ctx, 420.0));
            ui.label(RichText::new(&note.label).strong());
            ui.label(&note.line);
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("See it on the web").on_hover_text(note.link.as_str()).clicked() {
                    follow = Some(note.link.clone());
                }
                close = ui.button("Close").clicked();
            });
        });
        if close || follow.is_some() || modal.should_close() {
            self.shown = None;
        }
        follow
    }
}
