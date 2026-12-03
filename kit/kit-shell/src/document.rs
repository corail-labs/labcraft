//! A window of the system that holds one document (ide.md 9: a detached tab): a document window of the Craft runtime,
//! with its place in the taskbar, and a bar of its own over what the document shows. The bar has the mark of the IDE,
//! the name of the document in the middle, and the buttons of the window where the app draws them; its empty part moves
//! the window and a double click acts as the desktop says, as on the top bar.
//!
//! The window is placed when it opens, at the place the caller gives; from then on its place and its size are the
//! user's. A window placed at every pass would not stay maximized: the runtime would send it its place back.

use std::fmt::Debug;
use std::hash::Hash;

use craft_ui_contract::contract::{Props as _, ShowContainer as _};
use craft_ui_shell::shell::{DocumentWindow, Title, TitleBar};

use crate::top_bar;

/// What a document window shows.
pub struct Document<'a> {
    /// The mark of the IDE, an image drawn 16 points square at the start of the bar.
    pub mark: egui::ImageSource<'a>,
    /// The name of the IDE, which names the mark for the readers of the screen.
    pub name: &'a str,
    /// The name of the document: the title of the window and the middle of its bar.
    pub title: &'a str,
    /// Where the window opens, its outer rect in desktop points: given while it is not open yet, `None` once it is.
    pub place: Option<egui::Rect>,
}

/// What a document window did in this pass.
pub struct Shown {
    /// The window of the system, once it is open.
    pub viewport: Option<egui::ViewportId>,
    /// Its Close was clicked, or the system asked it to close: the window never closes itself, the app stops showing it.
    pub close: bool,
}

/// Shows the window of the document salted `salt` from `ui`, with its bar, then `body` in the room under it.
pub fn show(ui: &mut egui::Ui, salt: impl Hash + Debug, document: &Document<'_>, mut body: impl FnMut(&mut egui::Ui)) -> Shown {
    let mut window = DocumentWindow::new(document.title.to_owned()).id_salt(&salt);
    if let Some(place) = document.place {
        window = window.first_placed(place);
    }
    let mut close = false;
    let shown = window
        .show(ui, |ui, _| {
            close |= egui::Panel::top(egui::IdSalt::new(("document-bar", &salt)))
                .frame(egui::Frame::new())
                .show_separator_line(false)
                .show(ui, |ui| {
                    TitleBar::new()
                        .show_titled(
                            ui,
                            Title::new(document.title),
                            |ui, _| {
                                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                    top_bar::mark(ui, &document.mark, document.name)
                                });
                            },
                            |_, _| {},
                        )
                        .close_requested
                })
                .inner;
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| body(ui));
        })
        .output;
    let viewport = craft_ui_contract::runtime::windows::WindowHost::of(ui.ctx()).viewport_of(shown.response.id);
    Shown { viewport, close: close || shown.close_requested.is_some() }
}
