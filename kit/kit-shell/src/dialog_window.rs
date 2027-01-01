//! A dialog in a window of the system of its own, where the window that opens it has no room for it (ide.md 2 and 9): the line of its
//! title, whose drag moves the window, with the cross alone, then its content. Its size is the dialog's: the user does not change it.

use std::fmt::Debug;
use std::hash::Hash;

use craft_host::target::WindowChrome;
use craft_ui_contract::contract::{Props as _, ShowContainer as _, SizeLimits};
use craft_ui_contract::runtime::measure;
use craft_ui_contract::runtime::windows::{WindowAction, WindowHost};
use craft_ui_shell::shell::DocumentWindow;

use crate::dialog::{self, MARGIN, TITLE_MARGIN};

/// The size of the window of a dialog whose content, the line of its title included, takes `content`.
pub fn size(content: egui::Vec2) -> egui::Vec2 {
    content + egui::vec2(2.0 * MARGIN, TITLE_MARGIN + MARGIN)
}

/// What the window of a dialog did in this pass.
pub struct Shown {
    /// The window of the system, once it is open.
    pub viewport: Option<egui::ViewportId>,
    /// Its cross was clicked, or the system asked it to close: the window never closes itself, the app stops showing it.
    pub close: bool,
}

/// Shows the window of the dialog `title` from `ui`, salted `salt`, with what `body` puts in it. `place` is where it opens, in desktop
/// points, and its size; from then on its place is the user's.
pub fn show(ui: &mut egui::Ui, salt: impl Hash + Debug, title: &str, place: egui::Rect, is_open: bool, mut body: impl FnMut(&mut egui::Ui)) -> Shown {
    let size = place.size();
    let mut window =
        DocumentWindow::new(title.to_owned()).id_salt(&salt).resizable(false).overlay(|overlay| overlay.size_limits(SizeLimits::new(size, size)));
    // Placed at every pass, it would go back there each time the user moves it.
    if !is_open {
        window = window.first_placed(place);
    }
    let mut close = false;
    let shown = window
        .show(ui, |ui, _| {
            // The runtime also measures the content, unseen, in the main window: what the dialog holds is of its own window.
            if ui.is_sizing_pass() {
                ui.expand_to_include_rect(ui.max_rect());
                return;
            }
            let system = WindowHost::of(ui.ctx());
            // Where the system draws the title, the dialog has no second one.
            let titled = system.shell().window.chrome != WindowChrome::Native;
            let mut margin = egui::Margin::from(MARGIN);
            if titled {
                margin.top = egui::Margin::from(TITLE_MARGIN).top;
            }
            let ground = egui::Frame::new().fill(ui.ctx().global_style().visuals.window_fill()).inner_margin(margin);
            egui::CentralPanel::default().frame(ground).show(ui, |ui| {
                ui.set_style(ui.ctx().global_style());
                dialog::edges(ui);
                if titled {
                    let viewport = ui.ctx().viewport_id();
                    let follow = |ui: &egui::Ui, handle: egui::Rect| {
                        let handle = ui.interact(handle, ui.scope_id().with("move the window"), egui::Sense::DRAG);
                        if handle.drag_started_by(egui::PointerButton::Primary) {
                            system.act(viewport, WindowAction::StartMove);
                        }
                    };
                    // The buttons that macOS keeps over the content are its cross.
                    let lights = system.lights_room();
                    ui.horizontal(|ui| {
                        if let Some(lights) = lights.filter(|lights| lights.left() <= 0.0) {
                            ui.add_space((lights.width() - MARGIN).max(0.0));
                        }
                        ui.vertical(|ui| close |= dialog::title_line(ui, title, lights.is_none(), follow));
                    });
                }
                body(ui);
            });
        })
        .output;
    let viewport = WindowHost::of(ui.ctx()).viewport_of(shown.response.id);
    if let Some(viewport) = viewport {
        keep_size(ui.ctx(), viewport, size, is_open);
    }
    Shown { viewport, close: close || shown.close_requested.is_some() }
}

/// Holds the window at `size` points on a screen of another scale: the system turned its limits into pixels as it got them, and keeps
/// those.
fn keep_size(ctx: &egui::Context, viewport: egui::ViewportId, size: egui::Vec2, is_open: bool) {
    let Some(scale) = WindowHost::of(ctx).facts(viewport).and_then(|facts| facts.scale).filter(|_| !measure::active(ctx)) else { return };
    let id = egui::Id::unique("dialog-window-scale").with(viewport);
    let before = ctx.data_mut(|data| data.get_temp::<f32>(id).filter(|_| is_open));
    if before == Some(scale) {
        return;
    }
    ctx.data_mut(|data| data.insert_temp(id, scale));
    for command in [egui::ViewportCommand::MaxInnerSize(size), egui::ViewportCommand::MinInnerSize(size), egui::ViewportCommand::InnerSize(size)] {
        ctx.send_viewport_cmd_to(viewport, command);
    }
}
