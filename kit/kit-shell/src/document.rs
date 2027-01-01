//! A window of the system that holds one document (ide.md 9: a detached tab): a document window of the Craft runtime,
//! with its place in the taskbar, and a bar of its own over what the document shows. The bar has the mark of the IDE, a
//! button back to the main window, the name of the document in the middle, and the buttons of the window where the app
//! draws them; its empty part moves the window and a double click acts as the desktop says, as on the top bar.
//!
//! The window is placed when it opens, at the place the caller gives; from then on its place and its size are the
//! user's. A window placed at every pass would not stay maximized: the runtime would send it its place back.

use kit_i18n::tf;
use std::fmt::Debug;
use std::hash::Hash;

use craft_ui_contract::contract::{Props as _, ShowContainer as _};
use craft_ui_shell::shell::{DocumentWindow, Title, TitleBar};

use crate::icon::{self, Icon};
use crate::theme::{TITLE_ALONE, title_alone};
use crate::top_bar;

/// The most room that the name of the main window takes in a bar `bar` wide: longer, it is cut. In a narrow window, the
/// name of the document, in the middle, goes first.
fn back_width(bar: f32) -> f32 {
    (bar / 6.0).min(160.0)
}

/// What a document window shows.
pub struct Document<'a> {
    /// The mark of the IDE, an image drawn 16 points square at the start of the bar.
    pub mark: egui::ImageSource<'a>,
    /// The name of the IDE, which names the mark for the readers of the screen.
    pub name: &'a str,
    /// The name of the document: the title of the window and the middle of its bar.
    pub title: &'a str,
    /// The name of the main window, on the button that leads back to it; none, no button.
    pub back: Option<&'a str>,
    /// Where the window opens, its outer rect in desktop points: given while it is not open yet, `None` once it is.
    pub place: Option<egui::Rect>,
}

/// What a document window did in this pass.
pub struct Shown {
    /// The window of the system, once it is open.
    pub viewport: Option<egui::ViewportId>,
    /// Its Close was clicked, or the system asked it to close: the window never closes itself, the app stops showing it.
    pub close: bool,
    /// The button back to the main window was clicked: the app brings that window to the front.
    pub back: bool,
}

/// Shows the window of the document salted `salt` from `ui`, with its bar, then `body` in the room under it.
pub fn show(ui: &mut egui::Ui, salt: impl Hash + Debug, document: &Document<'_>, mut body: impl FnMut(&mut egui::Ui)) -> Shown {
    let mut window = DocumentWindow::new(document.title.to_owned()).id_salt(&salt);
    if let Some(place) = document.place {
        window = window.first_placed(place);
    }
    let (mut close, mut back) = (false, false);
    let shown = window
        .show(ui, |ui, _| {
            // The runtime also measures the content, unseen, in the main window, which has another room: egui would keep the sizes of
            // the panels drawn there, and the window would show them for one frame. The window has the size it was given.
            if ui.is_sizing_pass() {
                ui.expand_to_include_rect(ui.max_rect());
                return;
            }
            let most = back_width(ui.available_width());
            close |= egui::Panel::top(egui::IdSalt::new(("document-bar", &salt)))
                .frame(egui::Frame::new())
                // Its height from the first frame on, when egui has none to go by yet.
                .min_size(TITLE_ALONE)
                .show_separator_line(false)
                .show(ui, |ui| {
                    title_alone(ui, |ui| {
                        TitleBar::new()
                            .show_titled(
                                ui,
                                Title::new(document.title),
                                |ui, _| {
                                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                                        top_bar::mark(ui, &document.mark, document.name);
                                        back |= document.back.is_some_and(|name| back_to(ui, name, most).clicked());
                                    });
                                },
                                |_, _| {},
                            )
                            .close_requested
                    })
                })
                .inner;
            egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| body(ui));
        })
        .output;
    let viewport = craft_ui_contract::runtime::windows::WindowHost::of(ui.ctx()).viewport_of(shown.response.id);
    Shown { viewport, close: close || shown.close_requested.is_some(), back }
}

/// The button that leads back to the main window, named `name`, whose text is at most `most` wide.
fn back_to(ui: &mut egui::Ui, name: &str, most: f32) -> egui::Response {
    let says = tf!("Bring the window of {name} to the front", name);
    icon::button_text(ui, Icon::Back, name, most, says.as_str().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The button back to a project with a long name, in a bar `bar` wide.
    fn button(bar: f32) -> f32 {
        let ctx = egui::Context::default();
        let mut width = 0.0;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            width = back_to(ui, "a_project_whose_name_is_far_too_long_for_a_bar", back_width(bar)).rect.width();
        });
        // Nothing here is painted.
        output.textures_delta.clear();
        width
    }

    #[test]
    fn a_long_name_leaves_the_middle_of_the_bar_to_the_document() {
        let (wide, narrow) = (button(960.0), button(360.0));
        assert!((150.0..=194.0).contains(&wide), "the name is cut at 160 points: {wide}");
        assert!(narrow > 34.0 && narrow <= 94.0, "at a sixth of the bar: {narrow}");
    }

    /// The runtime measures the content of a window in the main window, where it has another room: egui would keep the sizes of
    /// the panels drawn there, and the window would show them for one frame.
    #[test]
    fn what_the_window_shows_is_never_drawn_to_be_measured() {
        let ctx = egui::Context::default();
        let mut drawn = Vec::new();
        for _ in 0..3 {
            let place = egui::Rect::from_min_size(egui::pos2(20.0, 20.0), egui::vec2(400.0, 300.0));
            let mark = egui::ImageSource::Uri("none".into());
            let document = Document { mark, name: "ide", title: "main", back: Some("project"), place: Some(place) };
            let input =
                egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                show(ui, "one", &document, |ui| drawn.push(ui.is_sizing_pass()));
            });
            output.textures_delta.clear();
        }
        assert!(!drawn.is_empty(), "the window is drawn");
        assert!(!drawn.contains(&true), "drawn in a measuring pass: {drawn:?}");
    }
}
