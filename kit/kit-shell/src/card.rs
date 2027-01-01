//! A card over the window: the name of a thing, one line on it, and its address on the web (About, ide.md 2).

use egui::RichText;
use kit_i18n::{Said, tl};

/// What a card says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub label: Said,
    pub line: Said,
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
        let modal = crate::dialog::show(ctx, egui::Modal::new(egui::Id::unique("kit-shell-card")), |ui| {
            ui.set_max_width(crate::dialog::width(ctx, 420.0));
            ui.label(RichText::new(note.label.to_string()).strong());
            ui.label(note.line.to_string());
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button(tl!("See it on the web")).on_hover_text(note.link.as_str()).clicked() {
                    follow = Some(note.link.clone());
                }
                close = ui.button(tl!("Close")).clicked();
            });
        });
        if close || follow.is_some() || modal.should_close() {
            self.shown = None;
        }
        follow
    }
}
